use crate::{
    agent::ContextRun,
    config::{Config, Repo},
    db::{pause, paused, when, Db},
    delivery::{commit, criteria, deliver, snapshot, Worktree},
    github::{label, number, stage, string},
    process::{clean, clip, git, hash, origin, run},
    queue::{Job, Outcome},
    security::{self, Profile, Report},
};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value as V};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

mod pr_body;

pub static STOP: AtomicBool = AtomicBool::new(false);
pub struct Service {
    pub cfg: Config,
    pub db: Db,
    pub(crate) config_path: PathBuf,
}
pub fn branch(r: &Repo, n: i64, title: &str) -> String {
    let s = title
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    format!(
        "{}{n}-{}",
        r.branch_prefix,
        if s.is_empty() {
            "fix".to_owned()
        } else {
            clip(&s, 40)
        }
    )
}
impl ContextRun<'_> {
    pub fn doctor(&self, bootstrap: bool) -> Result<()> {
        let r = self.repo;
        origin(r.cwd(), r)?;
        let who = r.gh(&["api", "user", "--jq", ".login"])?;
        ensure!(
            r.github.auth_user.is_empty() || r.github.auth_user.eq_ignore_ascii_case(&who),
            "wrong GitHub account"
        );
        let help = run(
            clean(&self.cfg.codex.executable, r.cwd(), r).args(["exec", "--help"]),
            "",
            60,
        )?
        .checked()?;
        for flag in [
            "--ephemeral",
            "--output-schema",
            "--output-last-message",
            "--json",
        ] {
            ensure!(
                help.contains(flag),
                "Codex CLI lacks {flag}. Set codex.executable to a compatible installation."
            );
        }
        run(
            clean(&self.cfg.codex.executable, r.cwd(), r).args(["login", "status"]),
            "",
            60,
        )?
        .checked()?;
        if self.cfg.workflow.blueprint.verify_lean {
            run(clean("lean", r.cwd(), r).arg("--version"), "", 60)?.checked()?;
        }
        if self.cfg.gstack.enabled {
            let g = &self.cfg.gstack;
            for s in g
                .implementation_skills
                .iter()
                .chain(&g.review_skills)
                .chain(&g.ci_skills)
            {
                if s != "cso" {
                    self.skill(s)?;
                }
            }
        }
        if !r.production_path.is_empty() {
            ensure!(
                Path::new(&r.production_path).is_dir(),
                "production directory missing"
            )
        }
        crate::rsi::ManagedWorker::connect(self.db, r).context("check managed PERFITRSI worker")?;
        if bootstrap {
            std::fs::create_dir_all(&r.worktree_root)?;
            let g = &r.github;
            for (l, col) in [
                (&g.ready_label, "0e8a16"),
                (&g.working_label, "fbca04"),
                (&g.failed_label, "b60205"),
                (&g.pr_label, "1d76db"),
            ] {
                r.gh(&["label", "create", l, "--color", col, "--force"])?;
            }
            if self.cfg.security_audit.enabled {
                r.gh(&[
                    "label",
                    "create",
                    &self.cfg.security_audit.issue_label,
                    "--color",
                    "5319e7",
                    "--force",
                ])?;
            }
        }
        Ok(())
    }
    pub fn poll(&self, which: Option<i64>) -> Result<usize> {
        let r = self.repo;
        let g = &r.github;
        if let Some(n) = which {
            let issue = r.issue(n)?;
            ensure!(
                label(&issue, &g.ready_label)
                    && !label(&issue, &g.working_label)
                    && issue["state"] != "CLOSED",
                "issue not ready or already claimed"
            );
            self.authorize(&issue)?;
            return Ok(usize::from(self.submit_issue(n)?));
        }
        let limit = g.max_issues_per_poll.max(1);
        let page_size = limit.clamp(30, 100) as usize;
        let mut count = 0;
        // Count newly accepted jobs, so labels on skipped items cannot block later pages.
        for page in 1.. {
            let items = r.ready_issues(page, page_size)?;
            for issue in &items {
                if issue.get("pull_request").is_some()
                    || !label(issue, &g.ready_label)
                    || label(issue, &g.working_label)
                    || !self.authorized(string(&issue["user"]["login"]))
                {
                    continue;
                }
                let n = issue["number"].as_i64().context("missing number")?;
                count += usize::from(self.submit_issue(n)?);
                if count as u64 >= limit {
                    break;
                }
            }
            if count as u64 >= limit || items.len() < page_size {
                break;
            }
        }
        self.poll_deployments()?;
        Ok(count)
    }
    fn submit_issue(&self, n: i64) -> Result<bool> {
        if self.cfg.workflow.durable() {
            return self.db.enqueue(
                &format!("issue:{}:{n}", self.repo.repository),
                &self.repo.repository,
                n,
                "issue-delivery",
                json!({"issue_number":n}),
                true,
            );
        }
        Self { issue: n, ..*self }.issue_job()?;
        Ok(true)
    }
    fn authorized(&self, login: &str) -> bool {
        let allowed = &self.cfg.automation.allowed_issue_authors;
        allowed.is_empty()
            || (!login.is_empty() && allowed.iter().any(|a| a.eq_ignore_ascii_case(login)))
    }
    fn authorize(&self, v: &V) -> Result<()> {
        if !self.authorized(string(&v["author"]["login"])) {
            return Err(pause("unauthorized issue author"));
        }
        Ok(())
    }
    fn issue_job(&self) -> Result<Outcome> {
        let r = self.repo;
        let g = &r.github;
        let n = self.issue;
        let issue = r.issue(n)?;
        self.authorize(&issue)?;
        let data = self.job.map_or(&V::Null, |j| &j.data);
        if self.run_id == 0
            && (!label(&issue, &g.ready_label)
                || label(&issue, &g.working_label)
                || issue["state"] == "CLOSED")
        {
            return Err(pause("issue no longer ready"));
        }
        let name = data["branch"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| branch(r, n, string(&issue["title"])));
        git(r.cwd(), &["check-ref-format", "--branch", &name])?;
        let id = if self.run_id > 0 {
            self.run_id
        } else if let Some(job) = self.job {
            job.start_run(&name)?
        } else {
            self.db.start(&r.repository, n, &name)?
        };
        let ctx = Self {
            run_id: id,
            ..*self
        };
        ctx.save("claimed", json!({}))?;
        let result = (|| {
            if let Some(job) = ctx.job {
                if job.iteration > 1 {
                    Worktree::reap(ctx, job.iteration - 1)?;
                    ctx.db.conn()?.execute(
                        "UPDATE runs SET status='running', detail='', updated_at=?
                         WHERE id=? AND status IN ('failed', 'needs_input')",
                        params![crate::db::now(), id],
                    )?;
                }
            }
            if r.rsi.is_some()
                && !label(&issue, &ctx.cfg.security_audit.issue_label)
                && data["audit_started"] != true
            {
                let Some(route) =
                    crate::rsi::route(ctx.db, r, id, n, data["exit_criteria"].is_array())?
                else {
                    return ctx.process(&issue, &name, data);
                };
                let mut effective = ctx.cfg.clone();
                route.configure(&mut effective);
                ContextRun {
                    cfg: &effective,
                    ..ctx
                }
                .process(&issue, &name, data)
            } else {
                ctx.process(&issue, &name, data)
            }
        })();
        if let Err(e) = &result {
            ctx.fence()?;
            let waiting = paused(e);
            let retry = self.job.is_some()
                && !waiting
                && data["_execution_failures"].as_u64().unwrap_or(0) + 1
                    < self.db.rt.max_execution_attempts;
            if retry {
                ctx.decision("retry", &e.to_string(), "pending")?
            } else {
                let status = if waiting { "needs_input" } else { "failed" };
                let msg = clip(&e.to_string(), 1000);
                ctx.db.finish(id, status, &msg)?;
                ctx.decision("terminal", &msg, status)?;
                let _ = r.labels(
                    n,
                    if waiting { "" } else { &g.failed_label },
                    &[&g.working_label, &g.ready_label],
                );
                let _ = r.comment(
                    n,
                    &format!(
                        "CTOLoop stopped ({status}). {} Resolve the issue and reapply {}.",
                        if waiting {
                            &msg
                        } else {
                            "See the local run history."
                        },
                        g.ready_label
                    ),
                );
            }
        }
        result
    }
    fn process(&self, issue: &V, branch: &str, data: &V) -> Result<Outcome> {
        let r = self.repo;
        let n = self.issue;
        let g = &r.github;
        let a = &self.cfg.automation;
        let w = &self.cfg.workflow;
        if data["governed"] == true && !w.governed() {
            return Err(pause("governance was disabled"));
        }
        if label(issue, &self.cfg.security_audit.issue_label) || data["audit_started"] == true {
            return self.audit_issue(issue, data);
        }
        if self.job.is_some() && data["commit_sha"].is_string() {
            return self.publish(issue, branch, string(&data["commit_sha"]), data, false);
        }
        crate::rsi::check_route(self.db, r, self.run_id)?;
        self.fence()?;
        if !label(issue, &g.working_label) {
            let mut remove = vec![g.ready_label.as_str()];
            if label(issue, &g.failed_label) {
                remove.push(&g.failed_label);
            }
            r.labels(n, &g.working_label, &remove)?;
            r.comment(
                n,
                &format!(
                    "{} {} claimed this issue for read-only triage.",
                    a.agent_icon, a.agent_name
                ),
            )?;
        }
        self.decision("claim", "Authorized issue event", "claimed")?;
        let triage = if data["exit_criteria"].is_array() {
            json!({"intent":"code_change","playbook":data["playbook"],"exit_criteria":data["exit_criteria"]})
        } else {
            self.ask(r.cwd(),"triage","Classify requests for changes as code_change with a playbook and observable criteria. For questions use conversation and answer in the user's language from repository evidence.",issue.clone())?
        };
        self.fence()?;
        if triage["intent"] == "conversation" {
            ensure!(!string(&triage["answer"]).trim().is_empty(), "empty answer");
            r.comment(n, string(&triage["answer"]))?;
            r.labels(n, "", &[&g.working_label])?;
            self.db
                .finish(self.run_id, "answered", string(&issue["url"]))?;
            self.decision("route", "read-only conversation", "answered")?;
            return Ok(Outcome::Done("answered".into()));
        }
        let criteria = criteria(&triage)?;
        let mut plan = json!({"playbook":triage["playbook"],"exit_criteria":criteria,"governed":w.governed(),"delivery_phase":"planned"});
        self.save("planned", plan.clone())?;
        self.decision("route", string(&triage["playbook"]), "planned")?;
        origin(r.cwd(), r)?;
        if r.find(branch)?.is_some()
            || !r
                .remote(r.cwd(), &["ls-remote", "--heads", "origin", branch])?
                .is_empty()
        {
            return Err(pause(
                "branch or PR already exists without a matching checkpoint",
            ));
        }
        r.remote(r.cwd(), &["fetch", "origin", &r.base_branch])?;
        let work = Worktree::new(*self, &format!("origin/{}", r.base_branch))?;
        let head = git(&work.path, &["rev-parse", "HEAD"])?;
        let tree = deliver(*self, issue, &triage, &work.path)?;
        self.fence()?;
        if snapshot(&work.path, &head)? != tree {
            return Err(pause("candidate changed after acceptance"));
        }
        crate::rsi::check_route(self.db, r, self.run_id)?;
        git(&work.path, &["diff", "--cached", "--check"])?;
        commit(
            r,
            &work.path,
            &["commit", "-m", &format!("fix: resolve issue #{n}")],
        )?;
        let sha = git(&work.path, &["rev-parse", "HEAD"])?;
        if git(&work.path, &["rev-parse", "HEAD^{tree}"])? != tree
            || git(&work.path, &["rev-parse", "HEAD^"])? != head
        {
            return Err(pause("unexpected commit contents"));
        }
        self.save(
            "committed",
            json!({"commit_sha":sha,"delivery_phase":"committed","accepted_tree":tree}),
        )?;
        plan["accepted_tree"] = json!(tree);
        self.publish(issue, branch, &sha, &plan, true)
    }
    fn publish(
        &self,
        issue: &V,
        branch: &str,
        sha: &str,
        plan: &V,
        fresh: bool,
    ) -> Result<Outcome> {
        let r = self.repo;
        let g = &r.github;
        let n = self.issue;
        let a = &self.cfg.automation;
        origin(r.cwd(), r)?;
        self.fence()?;
        if self.cfg.gstack.enabled
            && self
                .cfg
                .gstack
                .implementation_skills
                .iter()
                .any(|s| s == "cso")
        {
            let report = self
                .audit_revision(sha, Profile::Standard, &[])
                .map_err(pause)?;
            self.fence()?;
            self.db
                .record(self.run_id, "", "cso", serde_json::to_value(&report)?)?;
            if !report.passed() {
                return Err(pause(format!(
                    "cso blocked publication. See local evidence run {}",
                    self.run_id
                )));
            }
        }
        let mut existing = r.find(branch)?;
        if existing.is_none() {
            let remote = r.remote(r.cwd(), &["ls-remote", "--heads", "origin", branch])?;
            if remote.is_empty() {
                if !fresh
                    && plan["accepted_tree"].is_string()
                    && git(r.cwd(), &["rev-parse", &format!("{sha}^{{tree}}")]).map_err(pause)?
                        != plan["accepted_tree"]
                {
                    return Err(pause("local commit changed"));
                }
                self.fence()?;
                crate::rsi::check_route(self.db, r, self.run_id)?;
                r.remote(
                    r.cwd(),
                    &["push", "origin", &format!("{sha}:refs/heads/{branch}")],
                )?;
            } else if remote.split_whitespace().next() != Some(sha) {
                return Err(pause("remote head differs from checkpoint"));
            }
            self.save("pushed", json!({"delivery_phase":"pushed"}))?;
            existing = r.find(branch)?;
        }
        let url = if let Some(pr) = existing {
            if pr["headRefOid"] != sha
                || pr["baseRefName"] != r.base_branch
                || pr["headRefName"] != branch
            {
                return Err(pause("PR differs from checkpoint"));
            }
            string(&pr["url"]).to_string()
        } else {
            self.fence()?;
            crate::rsi::check_route(self.db, r, self.run_id)?;
            let title = clip(
                &format!("fix: resolve #{n} {}", string(&issue["title"])),
                240,
            );
            let entries = self.db.entries(self.run_id)?;
            let body = pr_body::render(n, sha, plan, self.run_id, &entries);
            let mut args = vec![
                "pr",
                "create",
                "--head",
                branch,
                "--base",
                &r.base_branch,
                "--title",
                &title,
                "--body",
                &body,
            ];
            if a.create_draft_pr {
                args.push("--draft")
            }
            r.gh(&args)?
                .lines()
                .last()
                .context("missing PR URL")?
                .trim()
                .into()
        };
        let pr = number(&url, &r.repository)?;
        self.save(
            "pr-created",
            json!({"pr_url":url,"delivery_phase":"pr-created"}),
        )?;
        let mut remove = vec![g.working_label.as_str()];
        for name in [&g.failed_label, &g.ready_label] {
            if label(issue, name) {
                remove.push(name);
            }
        }
        r.labels(n, &g.pr_label, &remove)?;
        if a.enable_auto_merge {
            self.fence()?;
            let method = format!("--{}", a.merge_method);
            let mut args = vec![
                "pr",
                "merge",
                &url,
                "--auto",
                &method,
                "--match-head-commit",
                sha,
            ];
            if a.delete_branch_after_merge {
                args.push("--delete-branch")
            }
            if let Err(e) = r.gh(&args) {
                self.decision("auto-merge", &e.to_string(), "failed")?;
            }
        }
        self.fence()?;
        self.db.finish(self.run_id, "pr-open", &url)?;
        if self.cfg.workflow.durable() {
            self.db.enqueue(&format!("pr:{}:{pr}",r.repository),&r.repository,n,"pr-lifecycle",json!({"pr_number":pr,"pr_url":url,"run_id":self.run_id,"accepted_head_sha":sha,"playbook":plan["playbook"],"exit_criteria":plan["exit_criteria"]}),false)?;
        }
        self.decision("delivery", &url, "pr-open")?;
        let _ = r.comment(n, &format!("Validated pull request opened: {url}"));
        Ok(Outcome::Done("pr-created".into()))
    }
    pub fn audit_revision(
        &self,
        revision: &str,
        profile: Profile,
        scopes: &[String],
    ) -> Result<Report> {
        security::scan(
            self.repo.cwd(),
            revision,
            &self.cfg.security_audit,
            profile,
            scopes,
        )
    }
    pub fn publish_audit_summary(&self, issue: i64, report: &Report) -> Result<()> {
        ensure!(issue > 0, "invalid issue number");
        origin(self.repo.cwd(), self.repo)?;
        self.authorize(&self.repo.issue(issue)?)?;
        self.repo.comment(issue, &report.summary())
    }
    fn audit_issue(&self, issue: &V, data: &V) -> Result<Outcome> {
        let audit = &self.cfg.security_audit;
        if !audit.enabled {
            return Err(pause("security-audit issue routing is disabled"));
        }
        if data["commit_sha"].is_string() {
            return Err(pause("issue route changed after delivery started"));
        }
        let r = self.repo;
        origin(r.cwd(), r)?;
        self.fence()?;
        let checkpoint =
            if data["audit_summary"].is_object() {
                data["audit_summary"].clone()
            } else if let Some(saved) =
                self.db.entries(self.run_id)?.into_iter().rev().find(|e| {
                    e["phase"] == "security-audit" && e["data"]["audit_summary"].is_object()
                })
            {
                saved["data"]["audit_summary"].clone()
            } else {
                self.save("audit-started", json!({"audit_started":true}))?;
                r.remote(r.cwd(), &["fetch", "origin", &r.base_branch])?;
                let mut report = self
                    .audit_revision(
                        &format!("origin/{}", r.base_branch),
                        audit.default_profile,
                        &[],
                    )
                    .map_err(pause)?;
                self.fence()?;
                report.persist(Path::new(&audit.state_root), &r.repository)?;
                let status = if report.passed() {
                    "audit-completed"
                } else {
                    "audit-findings"
                };
                let checkpoint =
                    json!({"status":status,"revision":report.revision,"body":report.summary()});
                let mut evidence = serde_json::to_value(&report)?;
                evidence["audit_summary"] = checkpoint.clone();
                self.db
                    .record(self.run_id, "", "security-audit", evidence)?;
                checkpoint
            };
        if !data["audit_summary"].is_object() {
            self.save("audit-reported", json!({"audit_summary":checkpoint}))?;
        }
        let revision = checkpoint["revision"]
            .as_str()
            .context("missing audit revision")?;
        let status = checkpoint["status"]
            .as_str()
            .context("missing audit status")?;
        if audit.publish_issue_summary {
            // GitHub may accept a comment even when the client loses its response.
            let marker = format!("<!-- ctoloop-audit:{} -->", self.run_id);
            let body = format!("{}\n\n{marker}", string(&checkpoint["body"]));
            let comments = crate::github::list(&issue["comments"]);
            let already_posted = if comments.iter().any(|v| v["body"] == body) {
                let login = r.gh(&["api", "user", "--jq", ".login"])?;
                comments
                    .iter()
                    .any(|v| v["body"] == body && v["author"]["login"] == login)
            } else {
                false
            };
            if !already_posted {
                self.fence()?;
                r.comment(self.issue, &body)?;
            }
        }
        self.fence()?;
        r.labels(
            self.issue,
            "",
            &[&r.github.ready_label, &r.github.working_label],
        )?;
        self.db.finish(self.run_id, status, revision)?;
        Ok(Outcome::Done(status.into()))
    }
    fn cleanup_issue(&self, job: &Job) -> Result<Outcome> {
        let iteration = job.data["iteration"].as_i64().context("missing attempt")?;
        Worktree::reap(*self, iteration)?;
        let original = self.db.status(string(&job.data["job_id"]))?;
        if original["iteration"] == iteration && original["state"] == "interrupted" {
            let r = self.repo;
            let g = &r.github;
            let issue = r.issue(self.issue)?;
            self.fence()?;
            if label(&issue, &g.working_label) {
                r.labels(
                    self.issue,
                    &g.failed_label,
                    &[&g.working_label, &g.ready_label],
                )?;
            }
        }
        Ok(Outcome::Done("cleaned-up".into()))
    }

    fn pr_job(&self, job: &Job) -> Result<Outcome> {
        let n = job.data["pr_number"].as_i64().context("missing PR")?;
        let url = string(&job.data["pr_url"]);
        let v = self.repo.lifecycle(n)?;
        self.fence()?;
        match string(&v["state"]) {
            "MERGED" => {
                if self.repo.production_path.is_empty() {
                    self.db.finish(self.run_id, "pr-merged", url)?;
                } else if self.cfg.workflow.production.durable_update {
                    self.schedule_update(url)?;
                }
                Ok(Outcome::Done("completed".into()))
            }
            "CLOSED" => {
                self.db.finish(self.run_id, "pr-closed", url)?;
                Ok(Outcome::Stopped("closed".into()))
            }
            _ => {
                let mut accepted = job.data["accepted_head_sha"].as_str().map(str::to_owned);
                if accepted.is_none() {
                    // Older watchers stored the latest observed head over the original.
                    accepted = self
                        .db
                        .conn()?
                        .query_row(
                            "SELECT json_extract(payload, '$.commit_sha') FROM durable_workflows
                         WHERE kind='issue-delivery' AND repository=? AND issue_number=?
                           AND json_extract(payload, '$.run_id')=?
                           AND json_type(payload, '$.commit_sha')='text'",
                            params![job.repo, job.issue, self.run_id],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()?;
                    if let Some(sha) = &accepted {
                        self.save("", json!({"accepted_head_sha":sha}))?;
                    }
                }
                let state = accepted
                    .as_deref()
                    .map_or("head_unverified", |sha| stage(&v, sha));
                self.decision("watcher", string(&v["head_sha"]), state)?;
                Ok(Outcome::Watch(
                    state.into(),
                    format!("{}#{n}", self.repo.repository),
                    v.to_string(),
                ))
            }
        }
    }
}

impl Service {
    pub fn new(path: &Path) -> Result<Self> {
        let config_path = path.canonicalize()?;
        let cfg = Config::load(&config_path)?;
        let db = Db::open(
            config_path.parent().context("missing root")?,
            cfg.workflow.runtime.clone(),
        )?;
        Ok(Self {
            cfg,
            db,
            config_path,
        })
    }
    pub fn context<'a>(&'a self, repo: &'a Repo) -> ContextRun<'a> {
        ContextRun {
            cfg: &self.cfg,
            db: &self.db,
            repo,
            run_id: 0,
            issue: 0,
            job: None,
        }
    }
    pub fn poll(&self, repo: Option<&str>, issue: Option<i64>) -> Result<usize> {
        if repo.is_some() || issue.is_some() {
            return self.context(self.cfg.repo(repo)?).poll(issue);
        }
        let mut total = 0;
        let mut errors = vec![];
        for repos in self
            .cfg
            .repositories
            .chunks(self.cfg.scheduler.max_parallel_repositories as usize)
        {
            thread::scope(|s| {
                let workers = repos
                    .iter()
                    .map(|r| s.spawn(move || self.context(r).poll(None)))
                    .collect::<Vec<_>>();
                for worker in workers {
                    match worker.join() {
                        Ok(Ok(n)) => total += n,
                        Ok(Err(e)) => errors.push(e.to_string()),
                        Err(_) => errors.push("worker panicked".into()),
                    }
                }
            });
        }
        ensure!(errors.is_empty(), "{}", errors.join(", "));
        Ok(total)
    }
    fn handle(&self, j: &Job) -> Result<Outcome> {
        let r = self.cfg.repo(Some(&j.repo))?;
        let ctx = ContextRun {
            job: Some(j),
            issue: j.issue,
            run_id: j.data["run_id"].as_i64().unwrap_or_default(),
            ..self.context(r)
        };
        match j.kind.as_str() {
            "issue-delivery" => ctx.issue_job(),
            "issue-cleanup" => ctx.cleanup_issue(j),
            "pr-lifecycle" => ctx.pr_job(j),
            "production-update" => ctx.deploy(string(&j.data["pr_url"])),
            _ => Err(pause("unknown workflow kind")),
        }
    }
    pub fn tick(&self) -> Result<bool> {
        let Some(j) = self.db.acquire()? else {
            return Ok(false);
        };
        let result = thread::scope(|s| {
            // Drop the sender on unwind before the scope joins the heartbeat.
            let (stop, rx) = mpsc::channel();
            let job = &j;
            s.spawn(move || {
                while rx.recv_timeout(Duration::from_secs(self.db.rt.heartbeat_seconds))
                    == Err(mpsc::RecvTimeoutError::Timeout)
                {
                    if job.heartbeat().is_err() {
                        break;
                    }
                }
            });
            let res = self.handle(&j);
            let _ = stop.send(());
            res
        });
        if let Err(e) = &result {
            eprintln!("{}: {e:#}", j.key)
        }
        j.apply(result)?;
        Ok(true)
    }
    pub fn observe(&self) -> Result<()> {
        let c = self.db.conn()?;
        let mut s = c.prepare(
            "SELECT w.id, w.workflow_id, d.repository, w.resource_id, w.last_observation
             FROM workflow_watches w JOIN durable_workflows d ON w.workflow_id=d.id
             WHERE w.active=1 AND w.next_check_at<=? AND w.event_type='github-pr'
             ORDER BY w.next_check_at LIMIT 50",
        )?;
        let rows = s
            .query_map([crate::db::now()], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, key, repo, resource, last) in rows {
            let next = when(self.db.rt.poll_fallback_seconds as i64);
            if c.execute(
                "UPDATE workflow_watches
             SET next_check_at=?1, updated_at=?2
             WHERE id=?3 AND active=1 AND next_check_at<=?2",
                params![next, crate::db::now(), id],
            )? == 0
            {
                continue;
            }
            let Some((_, n)) = resource.rsplit_once('#') else {
                continue;
            };
            let v = match self.cfg.repo(Some(&repo))?.lifecycle(n.parse()?) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("watch {key}: {e}");
                    continue;
                }
            };
            if serde_json::from_str::<V>(&last).ok().as_ref() != Some(&v) {
                self.db.notify(
                    &key,
                    &format!("poll-{id}-{}", hash(v.to_string())),
                    "github-pr",
                    &resource,
                    v,
                )?;
            }
        }
        Ok(())
    }
    pub fn retry_issue(&self, key: &str) -> Result<()> {
        ensure!(self.cfg.workflow.durable(), "durable runtime disabled");
        let job = self.db.status(key)?;
        ensure!(
            job["kind"] == "issue-delivery"
                && matches!(string(&job["status"]), "failed" | "needs_input"),
            "expected stopped issue job"
        );
        let repo = self.cfg.repo(Some(string(&job["repository"])))?;
        let issue = repo.issue(
            job["issue_number"]
                .as_i64()
                .context("missing issue number")?,
        )?;
        self.context(repo).authorize(&issue)?;
        ensure!(
            issue["state"] != "CLOSED" || job["payload"]["commit_sha"].is_string(),
            "issue is closed"
        );
        ensure!(
            job["payload"]["run_id"].is_number() || label(&issue, &repo.github.ready_label),
            "issue is not ready and has no delivery checkpoint"
        );
        ensure!(
            self.db
                .retry_issue(key, job["iteration"].as_i64().context("missing attempt")?)?,
            "job changed before retry"
        );
        Ok(())
    }

    pub fn retry(&self, key: &str) -> Result<()> {
        ensure!(
            self.cfg.workflow.production.durable_update,
            "durable updates disabled"
        );
        let v = self.db.status(key)?;
        ensure!(
            v["kind"] == "production-update"
                && matches!(string(&v["status"]), "failed" | "needs_input"),
            "expected stopped production job"
        );
        self.cfg.repo(Some(string(&v["repository"])))?;
        let mut data = v["payload"].clone();
        data.as_object_mut()
            .context("invalid checkpoint")?
            .remove("_execution_failures");
        ensure!(
            self.db.enqueue(
                key,
                string(&v["repository"]),
                v["issue_number"].as_i64().context("issue number missing")?,
                "production-update",
                data,
                true
            )?,
            "already queued"
        );
        Ok(())
    }
    pub fn watch(&self) -> Result<()> {
        fn wait(seconds: u64) {
            for _ in 0..seconds {
                if STOP.load(Ordering::Relaxed) {
                    break;
                }
                thread::sleep(Duration::from_secs(1))
            }
        }
        let mut managed = Vec::new();
        for repo in &self.cfg.repositories {
            if let Some(worker) = crate::rsi::ManagedWorker::connect(&self.db, repo)
                .with_context(|| format!("PERFITRSI startup for {}", repo.repository))?
            {
                managed.push((repo, worker));
            }
        }
        if STOP.load(Ordering::Relaxed) {
            return Ok(());
        }
        if let Some(ready) = std::env::var_os("CTOLOOP_READY_FILE") {
            std::fs::write(ready, std::process::id().to_string())
                .context("signal CTOLoop startup readiness")?;
        }
        thread::scope(|s| {
            for (repo, worker) in managed {
                eprintln!("PERFITRSI scheduler ready for {}", repo.repository);
                s.spawn(move || {
                    while !STOP.load(Ordering::Relaxed) {
                        if let Err(e) = worker.advance(&self.db, repo, &self.config_path) {
                            eprintln!("PERFITRSI {}: {e:#}", repo.repository);
                        }
                        wait(worker.interval());
                    }
                });
            }
            if self.cfg.workflow.durable() {
                s.spawn(|| {
                    while !STOP.load(Ordering::Relaxed) {
                        if let Err(e) = self.observe() {
                            eprintln!("watcher: {e:#}")
                        }
                        wait(2)
                    }
                });
                for _ in 0..self
                    .cfg
                    .scheduler
                    .max_parallel_repositories
                    .min(self.cfg.repositories.len() as u64)
                    .max(1)
                {
                    s.spawn(|| {
                        while !STOP.load(Ordering::Relaxed) {
                            match self.tick() {
                                Ok(true) => continue,
                                Ok(false) => (),
                                Err(e) => eprintln!("worker: {e:#}"),
                            }
                            wait(1)
                        }
                    });
                }
            }
            while !STOP.load(Ordering::Relaxed) {
                if let Err(e) = self.poll(None, None) {
                    eprintln!("poll: {e:#}")
                }
                wait(self.cfg.scheduler.poll_seconds)
            }
        });
        Ok(())
    }
}
