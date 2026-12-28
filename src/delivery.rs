use crate::{
    agent::{ContextRun, CONTRACTS},
    config::{relative, Blueprint, Check, Repo},
    db::{pause, paused},
    github::{list, string},
    images,
    process::{clean, clip, command, freeze, git, hash, run, tail},
};
use anyhow::{ensure, Context, Result};
use glob::Pattern;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as V};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub goal: String,
    pub depends_on: Vec<String>,
    pub owned_paths: Vec<String>,
    pub oracle: String,
}
fn covers(root: &str, p: &str) -> bool {
    root == "." || root == p || p.strip_prefix(root).is_some_and(|x| x.starts_with('/'))
}
pub fn plan(mut items: Vec<Item>, b: &Blueprint, checks: &[Check]) -> Result<Vec<Item>> {
    ensure!(
        !items.is_empty() && items.len() as u64 <= b.max_items,
        "invalid task count"
    );
    let mut ids = HashSet::new();
    for item in &mut items {
        ensure!(
            !item.id.is_empty()
                && item.id.len() <= 48
                && item
                    .id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
                && ids.insert(item.id.clone()),
            "invalid or duplicate task ID"
        );
        ensure!(
            !item.goal.trim().is_empty()
                && item.goal.chars().count() <= 1500
                && checks.iter().any(|c| c.name == item.oracle),
            "missing goal or unknown check"
        );
        ensure!(
            !item.owned_paths.is_empty()
                && item.owned_paths.len() <= 100
                && item.depends_on.len() <= 100,
            "invalid ownership or dependencies"
        );
        for p in &mut item.owned_paths {
            *p = p.trim_end_matches('/').into();
            ensure!(
                relative(p)
                    && p.len() <= 500
                    && !p.contains(['*', '?', '[', ']'])
                    && !p.chars().any(char::is_control),
                "invalid path"
            )
        }
    }
    let mut ancestors: HashMap<String, (HashSet<String>, u64)> = HashMap::new();
    let mut ordered: Vec<Item> = vec![];
    while !items.is_empty() {
        let pos = items
            .iter()
            .position(|i| i.depends_on.iter().all(|d| ancestors.contains_key(d)))
            .context("cycle or missing dependency")?;
        let i = items.remove(pos);
        let mut deps = HashSet::new();
        let mut depth = 1;
        for dep in &i.depends_on {
            deps.insert(dep.clone());
            deps.extend(ancestors[dep].0.clone());
            depth = depth.max(ancestors[dep].1 + 1);
        }
        ensure!(depth <= b.max_depth, "task depth exceeded");
        for other in &ordered {
            if !deps.contains(&other.id) {
                ensure!(
                    !i.owned_paths.iter().any(|a| other
                        .owned_paths
                        .iter()
                        .any(|b| covers(a, b) || covers(b, a))),
                    "unordered tasks overlap"
                )
            }
        }
        ancestors.insert(i.id.clone(), (deps, depth));
        ordered.push(i);
    }
    Ok(ordered)
}
pub fn score(text: &str) -> Result<f64> {
    let lines: Vec<_> = text
        .lines()
        .filter_map(|l| l.strip_prefix("SCORE:"))
        .collect();
    ensure!(lines.len() == 1, "expected a single SCORE line");
    let v: f64 = lines[0].trim().parse()?;
    ensure!(v.is_finite(), "nonfinite score");
    Ok(v)
}
pub fn criteria(triage: &V) -> Result<Vec<String>> {
    let name = string(&triage["playbook"]);
    let defaults = CONTRACTS["defaults"]
        .get(name)
        .context("unknown playbook")?;
    let mut result: Vec<_> = list(&triage["exit_criteria"])
        .iter()
        .map(|s| clip(string(s).trim(), 500))
        .filter(|s| !s.is_empty())
        .take(8)
        .collect();
    if result.is_empty() {
        result = serde_json::from_value(defaults.clone())?
    }
    Ok(result)
}
pub fn verify(v: &V, criteria: &[String]) -> Result<()> {
    if v["verdict"] == "needs_input" {
        return Err(pause(string(&v["summary"])));
    }
    ensure!(
        v["verdict"] == "pass" && list(&v["findings"]).is_empty(),
        "verification failed: {} {}",
        string(&v["summary"]),
        v["findings"]
    );
    let mut seen = HashSet::new();
    for e in list(&v["criteria"]) {
        ensure!(
            e["status"] == "satisfied"
                && !string(&e["evidence"]).trim().is_empty()
                && seen.insert(string(&e["criterion"]).trim()),
            "contradictory verifier evidence"
        )
    }
    ensure!(
        criteria.iter().all(|c| seen.contains(c.as_str())),
        "incomplete verifier evidence"
    );
    Ok(())
}

pub struct Worktree<'a> {
    pub path: PathBuf,
    repo: &'a Repo,
    _dir: tempfile::TempDir,
}
// Git enumerates sibling worktrees when registering and removing a checkout.
// Serialize those short mutations across workers, leaving candidate work parallel.
fn lock_worktrees(repo: &Repo) -> Result<std::fs::File> {
    let dir = std::fs::File::open(&repo.worktree_root)?;
    dir.lock()?;
    Ok(dir)
}
impl<'a> Worktree<'a> {
    fn run_prefix(ctx: ContextRun) -> String {
        let id = hash(ctx.db.path.as_os_str().as_encoded_bytes());
        format!("ctoloop-{}-{}-", &id[..12], ctx.run_id)
    }

    pub fn reap(ctx: ContextRun, through_iteration: i64) -> Result<()> {
        let repo = ctx.repo;
        if !Path::new(&repo.worktree_root).exists() {
            return Ok(());
        }
        let _guard = lock_worktrees(repo)?;
        ctx.fence()?;
        let prefix = Self::run_prefix(ctx);
        for entry in std::fs::read_dir(&repo.worktree_root)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some((iteration, suffix)) = name
                .to_str()
                .and_then(|n| n.strip_prefix(&prefix))
                .and_then(|n| n.split_once('-'))
            else {
                continue;
            };
            if !iteration
                .parse::<i64>()
                .is_ok_and(|i| i <= through_iteration)
                || suffix.len() != 6
                || !suffix.bytes().all(|b| b.is_ascii_alphanumeric())
                || !entry.file_type()?.is_dir()
            {
                continue;
            }
            let path = entry.path().join(&name);
            if path.exists() {
                git(
                    repo.cwd(),
                    &[
                        "worktree",
                        "remove",
                        "--force",
                        path.to_str().context("invalid worktree path")?,
                    ],
                )?;
            }
            std::fs::remove_dir_all(entry.path())?;
        }
        Ok(())
    }

    pub fn new(ctx: ContextRun<'a>, tip: &str) -> Result<Self> {
        let repo = ctx.repo;
        std::fs::create_dir_all(&repo.worktree_root)?;
        let _guard = lock_worktrees(repo)?;
        ctx.fence()?;
        let prefix = ctx.job.map_or_else(
            || "ctoloop-".to_owned(),
            |j| format!("{}{}-", Self::run_prefix(ctx), j.iteration),
        );
        let dir = tempfile::Builder::new()
            .prefix(&prefix)
            .tempdir_in(&repo.worktree_root)?;
        let path = dir
            .path()
            .join(dir.path().file_name().context("worktree name")?);
        git(
            repo.cwd(),
            &[
                "worktree",
                "add",
                "--detach",
                path.to_str().context("invalid worktree path")?,
                tip,
            ],
        )?;
        Ok(Self {
            path,
            repo,
            _dir: dir,
        })
    }
}
impl Drop for Worktree<'_> {
    fn drop(&mut self) {
        let Ok(_guard) = lock_worktrees(self.repo) else {
            return;
        };
        let _ = git(
            self.repo.cwd(),
            &[
                "worktree",
                "remove",
                "--force",
                &self.path.to_string_lossy(),
            ],
        );
    }
}
pub fn snapshot(p: &Path, head: &str) -> Result<String> {
    if git(p, &["rev-parse", "HEAD"])? != head {
        return Err(pause("unexpected commit"));
    }
    git(p, &["add", "--all"])?;
    git(p, &["write-tree"])
}
pub(crate) fn restore(p: &Path, tree: &str) -> Result<()> {
    git(
        p,
        &[
            "restore",
            &format!("--source={tree}"),
            "--staged",
            "--worktree",
            "--",
            ".",
        ],
    )
    .map_err(pause)?;
    Ok(())
}
fn changed(p: &Path) -> Result<Vec<String>> {
    let d = git(
        p,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "HEAD",
        ],
    )?;
    let paths: Vec<_> = d.split_terminator('\0').map(str::to_owned).collect();
    ensure!(!paths.is_empty(), "no changed paths");
    Ok(paths)
}
pub fn check_paths(
    paths: &[String],
    roots: &[String],
    protected: &[String],
    frozen: &[String],
) -> Result<()> {
    for path in paths {
        for pattern in protected.iter().chain(frozen) {
            if Pattern::new(pattern)?.matches(path) || covers(pattern.trim_end_matches('/'), path) {
                return Err(pause(format!("protected path changed: {path}")));
            }
        }
        ensure!(
            roots.iter().any(|r| covers(r, path)),
            "path outside task ownership: {path}"
        );
    }
    Ok(())
}
pub fn commit(repo: &Repo, path: &Path, args: &[&str]) -> Result<String> {
    let mut c = clean("git", path, repo);
    c.args([
        "-c",
        &format!("user.name={}", repo.git_user_name),
        "-c",
        &format!("user.email={}", repo.git_user_email),
    ])
    .args(args);
    run(&mut c, "", 120)?.checked()
}

struct Candidate {
    tree: String,
    score: Option<f64>,
    diff: String,
    strategy: String,
}
struct Round<'a> {
    item: &'a Item,
    tip: &'a str,
    last: bool,
    attempt: u64,
    feedback: &'a str,
    repair: &'a str,
}
struct Delivery<'a> {
    ctx: ContextRun<'a>,
    issue: &'a V,
    triage: &'a V,
    base: String,
    policy: String,
    python_policy: String,
    checks: Vec<Check>,
    criteria: Vec<String>,
    images: Vec<PathBuf>,
    history: Vec<V>,
    lessons: Vec<V>,
    baseline: Option<f64>,
    root: &'a Path,
}
impl Delivery<'_> {
    fn matches_policy(&self, evidence: &V) -> bool {
        evidence["policy"] == self.policy || evidence["policy"] == self.python_policy
    }
    fn event(&self, id: &str, phase: &str, mut data: V) -> Result<()> {
        let w = &self.ctx.cfg.workflow;
        let k = &w.knowledge;
        data["share"] = json!(
            k.enabled
                && ((phase == "accepted" && k.record_accepted_solutions)
                    || (phase == "rejected" && k.record_failures))
        );
        data["version"] = json!(1);
        data["base"] = json!(self.base);
        data["policy"] = json!(self.policy);
        data["playbook"] = self.triage["playbook"].clone();
        self.ctx.fence()?;
        self.ctx.db.record(self.ctx.run_id, id, phase, data)
    }
    fn prior(&self, id: &str, phase: &str) -> Vec<V> {
        self.history
            .iter()
            .filter(|e| e["item"] == id && e["phase"] == phase)
            .map(|e| e["data"].clone())
            .collect()
    }
    fn tasks(&self) -> Result<Vec<Item>> {
        let w = &self.ctx.cfg.workflow;
        let previous = self.prior("", "blueprint");
        let saved = previous.last();
        if saved.is_some_and(|data| !self.matches_policy(data)) {
            return Err(pause("issue, base or policy changed during recovery"));
        }
        let items = if w.enabled && w.blueprint.enabled {
            let raw = if let Some(data) = saved {
                data["items"].clone()
            } else {
                let v=self.ctx.ask(self.root,"blueprint","Decompose the request into a DAG. Use literal repository relative paths, short alphanumeric IDs, and named oracles. Tasks sharing paths must be ordered by dependencies.",json!({"issue":self.issue,"criteria":self.criteria,"oracles":self.checks.iter().map(|v|&v.name).collect::<Vec<_>>(),"limits":w.blueprint,"lessons":self.lessons}))?;
                v["items"].clone()
            };
            serde_json::from_value(raw).map_err(pause)?
        } else {
            vec![Item {
                id: "issue".into(),
                goal: string(&self.issue["title"]).into(),
                depends_on: vec![],
                owned_paths: vec![".".into()],
                oracle: self
                    .checks
                    .first()
                    .map(|v| v.name.clone())
                    .unwrap_or_default(),
            }]
        };
        let items = if w.enabled && w.blueprint.enabled {
            plan(items, &w.blueprint, &self.checks).map_err(pause)?
        } else {
            items
        };
        if w.enabled && w.blueprint.verify_lean {
            let mut edges = vec![];
            for (i, item) in items.iter().enumerate() {
                for dep in &item.depends_on {
                    let n = items
                        .iter()
                        .position(|x| &x.id == dep)
                        .context("dependency unavailable")?;
                    edges.push(format!("({n},{i})"));
                }
            }
            let source=format!("def edges : List (Nat × Nat) := [{}]\nexample : edges.all (fun e => decide (e.1 < e.2)) = true := by decide\n",edges.join(","));
            run(
                clean("lean", self.root, self.ctx.repo).arg("--stdin"),
                &source,
                60,
            )
            .and_then(|o| o.checked())
            .map_err(pause)?;
        }
        if previous.is_empty() {
            self.event("","blueprint",json!({"items":items,"criteria":self.criteria,"commands":self.checks,"frozen_paths":self.ctx.repo.frozen_paths}))?;
        }
        Ok(items)
    }
    fn validate(
        &self,
        path: &Path,
        head: &str,
        tree: &str,
        id: &str,
        stage: &str,
        only: Option<&str>,
    ) -> Result<(V, Option<f64>)> {
        let mut results = json!({});
        let mut metric = None;
        for c in &self.checks {
            if only.is_some_and(|name| name != c.name) {
                continue;
            }
            self.ctx.fence()?;
            let started = Instant::now();
            let out = command(c, path, self.ctx.repo, self.ctx.budget(false)?);
            let (code, text) = match out {
                Ok(o) => (o.code, o.text),
                Err(e) => (-1, e.to_string()),
            };
            self.event(id,"receipt",json!({"name":c.name,"argv":c.argv,"stage":stage,"exit_code":code,"output_sha256":hash(&text),"tree":tree,"elapsed_ms":started.elapsed().as_millis() as u64}))?;
            if snapshot(path, head)? != tree {
                return Err(pause("validator modified candidate"));
            }
            ensure!(
                code == 0,
                "check {} failed ({code}): {}",
                c.name,
                tail(&text, 1200)
            );
            if c.name == self.ctx.repo.score_command {
                metric = Some(score(&text)?)
            }
            results[&c.name] = json!(tail(&text, 1500));
        }
        Ok((results, metric))
    }
    fn rank(&self, n: f64) -> f64 {
        if self.ctx.repo.minimize_score {
            -n
        } else {
            n
        }
    }
    fn inspect(&self, round: &Round, path: &Path, head: &str, tree: &str) -> Result<Option<f64>> {
        let item = round.item;
        let (evidence, score) = self.validate(
            path,
            head,
            tree,
            &item.id,
            if round.last { "full" } else { "task" },
            if round.last { None } else { Some(&item.oracle) },
        )?;
        if round.last {
            if let Some(base) = self.baseline {
                ensure!(
                    self.rank(score.context("missing candidate score")?) > self.rank(base),
                    "score did not improve"
                )
            }
        }
        let w = &self.ctx.cfg.workflow;
        if w.enabled && w.independent_verifier {
            let criteria = if round.last {
                self.criteria.clone()
            } else {
                vec![item.goal.clone()]
            };
            let v = self.ctx.ask(
                path,
                "verify",
                "Independently inspect the entire diff against HEAD including staged files. Require concrete evidence for every exact criterion. Use needs_changes for actionable issues and needs_input for unresolved product decisions. Do not rely on author claims. For integrated changes, list up to four concrete scenarios the available checks did not cover in verification_gaps, and up to four changes that would be difficult to undo and why in rollback_risks. These notes appear in the PR. Use short, standalone descriptions based on the diff and validation coverage. Avoid quoting logs, commands, issue text, URLs, secrets, private data or environment values. Leave either list empty when there is nothing specific to report.",
                json!({"criteria":criteria,"validation":evidence,"paths":changed(path)?,"issue":self.issue,"current_task":item,"integrated":round.last}),
            )?;
            let verified = verify(&v, &criteria);
            let unchanged = snapshot(path, head)? == tree;
            let mut record = json!({
                "tree":tree,"score":score,"verdict":v["verdict"],"evidence_sha256":hash(v.to_string())
            });
            if round.last && unchanged && verified.is_ok() {
                record["pr_review"] = json!({
                    "verification_gaps": v["verification_gaps"],
                    "rollback_risks": v["rollback_risks"],
                });
            }
            self.event(&item.id, "verification", record)?;
            self.ctx
                .decision("verification", string(&v["summary"]), string(&v["verdict"]))?;
            if !unchanged {
                return Err(pause("verifier modified candidate"));
            }
            verified?;
        }
        Ok(score)
    }

    fn candidate(
        &self,
        round: &Round,
        strategy: String,
    ) -> Result<std::result::Result<Candidate, (String, String)>> {
        let r = self.ctx.repo;
        let work = Worktree::new(self.ctx, round.tip)?;
        let path = &work.path;
        if !round.repair.is_empty() {
            restore(path, round.repair)?;
        }
        self.ctx.implement(path,json!({"current_task":round.item,"strategy":strategy,"feedback":round.feedback,"iteration":round.attempt,"criteria":self.criteria,"lessons":self.lessons,"issue":self.issue}),&self.images)?;
        let tree = snapshot(path, round.tip)?;
        let mut repair = String::new();
        let evaluate = || -> Result<Candidate> {
            let names = changed(path)?;
            check_paths(
                &names,
                &round.item.owned_paths,
                &self.ctx.cfg.automation.protected_paths,
                &r.frozen_paths,
            )?;
            repair = tree.clone();
            let diff = git(
                path,
                &["diff", "--cached", "--no-ext-diff", "--no-textconv"],
            )?;
            let metric = if round.last && round.tip != self.base {
                self.validate(
                    path,
                    round.tip,
                    &tree,
                    &round.item.id,
                    "task",
                    Some(&round.item.oracle),
                )?;
                let integrated = Worktree::new(self.ctx, &self.base)?;
                restore(&integrated.path, &tree)?;
                self.inspect(round, &integrated.path, &self.base, &tree)?
            } else {
                self.inspect(round, path, round.tip, &tree)?
            };
            self.event(
                &round.item.id,
                "eligible",
                json!({"score":metric,"tree":tree,"attempt":round.attempt}),
            )?;
            Ok(Candidate {
                tree: tree.clone(),
                score: metric,
                diff: clip(&diff, 10000),
                strategy: strategy.clone(),
            })
        };
        let mut evaluate = evaluate;
        match evaluate() {
            Ok(c) => Ok(Ok(c)),
            Err(e) if paused(&e) => Err(e),
            Err(e) => {
                let msg = e.to_string();
                self.event(&round.item.id,"rejected",json!({"tree":tree,"strategy":strategy,"reason":clip(msg.lines().next().unwrap_or_default(),250),"evidence_sha256":hash(&msg),"attempt":round.attempt}))?;
                Ok(Err((msg, repair)))
            }
        }
    }
    fn choose(&self, mut candidates: Vec<Candidate>, last: bool) -> Result<Candidate> {
        if last && self.baseline.is_some() {
            let best = candidates
                .iter()
                .filter_map(|c| c.score)
                .map(|s| self.rank(s))
                .fold(f64::NEG_INFINITY, f64::max);
            candidates.retain(|c| c.score.is_some_and(|s| self.rank(s) == best));
        }
        if candidates.len() == 1 {
            return Ok(candidates.remove(0));
        }
        candidates.shuffle(&mut rand::thread_rng());
        let mut diffs = json!({});
        for (i, c) in candidates.iter().enumerate() {
            diffs[format!("C{i}")] = json!(c.diff);
        }
        let choice = self.ctx.ask(
            self.root,
            "choice",
            "Choose the simplest correct anonymous diff by exact candidate ID.",
            json!({"criteria":self.criteria,"diffs":diffs}),
        )?;
        let i = (0..candidates.len())
            .find(|i| choice["selected"] == format!("C{i}"))
            .ok_or_else(|| pause("invalid blind review selection"))?;
        self.event(
            "",
            "selection",
            json!({"tree":candidates[i].tree,"evidence_sha256":hash(choice.to_string())}),
        )?;
        Ok(candidates.remove(i))
    }
    fn solve(&self, tip: &str, item: &Item, last: bool) -> Result<Candidate> {
        let w = &self.ctx.cfg.workflow;
        let mut stalls = self.prior(&item.id, "stall");
        let mut feedback = stalls
            .last()
            .map(|v| string(&v["reason"]).to_owned())
            .unwrap_or_default();
        let rounds = if w.enabled { w.max_iterations } else { 1 };
        for attempt in stalls.len() as u64 + 1..=rounds {
            crate::rsi::check_route(self.ctx.db, self.ctx.repo, self.ctx.run_id)?;
            let failures = attempt - 1;
            if w.enabled && w.looper.enabled && failures >= w.looper.pause_after_stalls {
                break;
            }
            self.ctx
                .save(&format!("{}:attempt:{attempt}", item.id), json!({}))?;
            let mut strategy = if attempt == 1 {
                "minimal change".to_string()
            } else {
                format!("repair from evidence {failures}")
            };
            let mut evidence = String::new();
            let mut repair = stalls
                .last()
                .map(|s| string(&s["repair_tree"]))
                .unwrap_or_default();
            if w.enabled && w.looper.enabled && failures >= w.looper.replan_after_stalls {
                let advice = self.ctx.ask(
                    self.root,
                    "replan",
                    "Propose a distinct approach with fresh evidence.",
                    json!({"feedback":feedback,"task":item,"failures":stalls}),
                )?;
                strategy = clip(string(&advice["strategy"]).trim(), 600);
                evidence = clip(string(&advice["evidence"]).trim(), 600);
                if strategy.is_empty()
                    || evidence.is_empty()
                    || stalls.iter().any(|s| {
                        string(&s["strategy"]).eq_ignore_ascii_case(&strategy)
                            || s["evidence"] == evidence
                    })
                {
                    return Err(pause("repeated strategy or missing evidence"));
                }
                self.event(&item.id, "replan", advice)?;
                repair = "";
            }
            let count =
                if w.enabled && w.compete.enabled && failures >= w.compete.trigger_after_failures {
                    w.compete.max_candidates
                } else {
                    1
                };
            let workers = if w.strategy.allow_parallel && w.budget.max_tokens_per_issue == 0 {
                w.strategy.max_workers
            } else {
                1
            };
            let round = Round {
                item,
                tip,
                last,
                attempt,
                feedback: &feedback,
                repair,
            };
            let mut choices = vec![];
            let mut errors = vec![];
            let mut next = String::new();
            for chunk in (0..count).collect::<Vec<_>>().chunks(workers as usize) {
                let results = std::thread::scope(|scope| {
                    let mut threads = vec![];
                    for &i in chunk {
                        let route = if i == 0 {
                            strategy.clone()
                        } else {
                            format!("{strategy}, independent alternative {i}")
                        };
                        let round = &round;
                        threads.push(scope.spawn(move || self.candidate(round, route)));
                    }
                    threads
                        .into_iter()
                        .map(|h| {
                            h.join()
                                .map_err(|_| anyhow::anyhow!("candidate worker panicked"))?
                        })
                        .collect::<Result<Vec<_>>>()
                })?;
                for result in results {
                    match result {
                        Ok(c) => choices.push(c),
                        Err((msg, snapshot)) => {
                            errors.push(msg);
                            if next.is_empty() {
                                next = snapshot
                            }
                        }
                    }
                }
            }
            if !choices.is_empty() {
                return self.choose(choices, last);
            }
            feedback = clip(&errors.join("\n"), 6000);
            let failure = json!({"strategy":strategy,"evidence":evidence,"reason":clip(feedback.lines().next().unwrap_or_default(),250),"repair_tree":next,"evidence_sha256":hash(&feedback)});
            self.event(&item.id, "stall", failure.clone())?;
            stalls.push(failure);
        }
        Err(pause(format!(
            "{} stopped after {} unsuccessful rounds",
            item.id,
            stalls.len()
        )))
    }
    fn execute(&mut self) -> Result<String> {
        let tasks = self.tasks()?;
        let r = self.ctx.repo;
        if !r.score_command.is_empty() {
            self.baseline = if let Some(v) = self.prior("", "baseline").last() {
                Some(v["score"].as_f64().context("bad baseline")?)
            } else {
                let base = self
                    .validate(
                        self.root,
                        &self.base,
                        &git(self.root, &["write-tree"])?,
                        "",
                        "baseline",
                        Some(&r.score_command),
                    )
                    .map_err(pause)?
                    .1
                    .context("missing baseline")?;
                self.event("", "baseline", json!({"score":base}))?;
                Some(base)
            };
        }
        let mut tip = self.base.clone();
        let mut tree = String::new();
        let mut winner_score = None;
        for (i, item) in tasks.iter().enumerate() {
            if let Some(saved) = self.prior(&item.id, "accepted").last() {
                if saved["parent"] != tip || !self.matches_policy(saved) {
                    return Err(pause("checkpoint mismatch"));
                }
                tip = string(&saved["tip"]).into();
                tree = string(&saved["tree"]).into();
                if git(
                    self.root,
                    &["rev-parse", "--verify", &format!("{tip}^{{tree}}")],
                )
                .map_err(pause)?
                    != tree
                {
                    return Err(pause("missing snapshot"));
                }
                winner_score = saved["score"].as_f64();
                continue;
            }
            let winner = self.solve(&tip, item, i + 1 == tasks.len())?;
            self.ctx.save(&format!("{}:accepted", item.id), json!({}))?;
            tree = winner.tree;
            winner_score = winner.score;
            let parent = tip;
            tip = commit(
                r,
                self.root,
                &[
                    "commit-tree",
                    &tree,
                    "-p",
                    &parent,
                    "-m",
                    &format!("Task {}", item.id),
                ],
            )?;
            self.event(&item.id,"accepted",json!({"tree":tree,"tip":tip,"parent":parent,"strategy":winner.strategy,"score":winner_score,"goal":item.goal}))?;
        }
        let pristine = git(self.root, &["rev-parse", "HEAD^{tree}"])?;
        if snapshot(self.root, &self.base)? != pristine || tree == pristine {
            return Err(pause("empty result or modified publication worktree"));
        }
        restore(self.root, &tree)?;
        if snapshot(self.root, &self.base)? != tree {
            return Err(pause("integration mismatch"));
        }
        if self.ctx.cfg.workflow.governed() {
            let metric = self
                .validate(self.root, &self.base, &tree, "", "acceptance", None)
                .map_err(pause)?
                .1;
            if let Some(s) = winner_score {
                if self.rank(metric.context("missing score")?) < self.rank(s) {
                    return Err(pause("score regressed on recheck"));
                }
            }
        }
        self.ctx.budget(false)?;
        self.event("", "acceptance", json!({"tree":tree,"score":winner_score}))?;
        self.ctx.decision("acceptance", &tree, "accepted")?;
        Ok(tree)
    }
}
pub fn deliver(ctx: ContextRun, issue: &V, triage: &V, root: &Path) -> Result<String> {
    let base = git(root, &["rev-parse", "HEAD"])?;
    let checks = freeze(root, &ctx.repo.validation).map_err(pause)?;
    let criteria = criteria(triage)?;
    let policy = hash(
        json!([
            base,
            issue["title"],
            issue["body"],
            triage["playbook"],
            criteria,
            checks,
            ctx.repo.frozen_paths,
            ctx.repo.score_command,
            ctx.repo.minimize_score,
            ctx.cfg.automation.protected_paths,
            ctx.cfg.workflow
        ])
        .to_string(),
    );
    let history = ctx.db.entries(ctx.run_id)?;
    let python_policy = crate::legacy::delivery(ctx, &base, issue, triage, &criteria, &checks);
    let knowledge = &ctx.cfg.workflow.knowledge;
    let lessons = if ctx.cfg.workflow.enabled && knowledge.enabled {
        ctx.db
            .lessons(
                &ctx.repo.repository,
                string(&triage["playbook"]),
                ctx.run_id,
            )?
            .into_iter()
            .filter(|v| {
                if v["phase"] == "accepted" {
                    knowledge.record_accepted_solutions
                } else {
                    knowledge.record_failures
                }
            })
            .collect()
    } else {
        vec![]
    };
    let dir = tempfile::tempdir()?;
    let images = images::download(ctx.repo, &ctx.cfg.automation, issue, dir.path())?;
    Delivery {
        ctx,
        issue,
        triage,
        base,
        policy,
        python_policy,
        checks,
        criteria,
        images,
        history,
        lessons,
        baseline: None,
        root,
    }
    .execute()
}
