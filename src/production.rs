use crate::{
    agent::ContextRun,
    config::{Check, Repo},
    db::pause,
    github::{number, string},
    process::{command, freeze, git, hash, origin},
    queue::Outcome,
};
use anyhow::{ensure, Context, Result};
use rusqlite::params;
use serde_json::{json, Value as V};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

fn target(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(crate::config::relative(name), "unsafe tracked path");
    let mut dest = root.to_path_buf();
    for part in name.split('/') {
        dest.push(part);
        ensure!(!dest.is_symlink(), "symbolic link in production path");
    }
    Ok(dest)
}
pub fn copy_tracked(checkout: &Path, dest: &Path, previous: &str, commit: &str) -> Result<()> {
    let paths = git(checkout, &["ls-tree", "-rz", "--name-only", commit])?;
    let names: HashSet<_> = paths.split_terminator('\0').collect();
    let old = git(checkout, &["ls-tree", "-rz", "--name-only", previous])?;
    for name in old.split_terminator('\0').filter(|p| !names.contains(p)) {
        let p = target(dest, name)?;
        if p.exists() {
            ensure!(p.is_file(), "refusing to delete directory");
            fs::remove_file(p)?;
        }
    }
    for name in names {
        let src = target(checkout, name)?;
        let dst = target(dest, name)?;
        ensure!(src.is_file(), "only regular files are supported");
        let parent = dst.parent().context("missing parent")?;
        fs::create_dir_all(parent)?;
        let tmp = tempfile::NamedTempFile::new_in(parent)?;
        fs::copy(src, tmp.path())?;
        tmp.persist(dst)?;
    }
    Ok(())
}
fn verify(r: &Repo, path: &Path) -> Result<()> {
    origin(path, r)?;
    ensure!(
        git(path, &["branch", "--show-current"])? == r.base_branch,
        "unexpected production branch"
    );
    ensure!(
        git(path, &["status", "--porcelain", "--untracked-files=no"])?.is_empty(),
        "tracked production changes"
    );
    Ok(())
}
fn paths(r: &Repo) -> Result<(&Path, &Path)> {
    let dest = Path::new(&r.production_path);
    ensure!(
        !r.production_path.is_empty() && dest.is_dir(),
        "missing production destination"
    );
    let checkout = if r.production_checkout_path.is_empty() {
        dest
    } else {
        Path::new(&r.production_checkout_path)
    };
    if checkout != dest && !checkout.join(".git").exists() {
        ensure!(
            !checkout.exists() || checkout.read_dir()?.next().is_none(),
            "checkout must be empty"
        );
        origin(r.cwd(), r)?;
        fs::create_dir_all(checkout)?;
        let url = git(r.cwd(), &["remote", "get-url", "origin"])?;
        r.remote(
            r.cwd(),
            &[
                "clone",
                "--single-branch",
                "--branch",
                &r.base_branch,
                &url,
                &r.production_checkout_path,
            ],
        )?;
    }
    verify(r, checkout)?;
    Ok((dest, checkout))
}
fn sync(r: &Repo, path: &Path) -> Result<String> {
    r.remote(path, &["fetch", "origin", &r.base_branch])?;
    let remote = format!("origin/{}", r.base_branch);
    git(path, &["merge", "--ff-only", &remote])?;
    let head = git(path, &["rev-parse", "HEAD"])?;
    ensure!(
        head == git(path, &["rev-parse", &remote])?,
        "production ahead of origin"
    );
    Ok(head)
}
pub fn manual(r: &Repo) -> Result<String> {
    let (dest, checkout) = paths(r)?;
    let prior = git(checkout, &["rev-parse", "HEAD"])?;
    let commit = sync(r, checkout)?;
    if dest != checkout {
        copy_tracked(checkout, dest, &prior, &commit)?;
    }
    Ok(commit)
}
fn policy(ctx: ContextRun) -> String {
    let r = ctx.repo;
    hash(
        json!([
            r.repository,
            r.base_branch,
            r.production_path,
            r.production_checkout_path,
            r.production_commands,
            r.health_checks,
            ctx.cfg.workflow.production.verify_after_update
        ])
        .to_string(),
    )
}
fn execute(r: &Repo, c: &Check, path: &Path) -> Result<()> {
    for check in freeze(path, std::slice::from_ref(c))? {
        let res = command(&check, path, r, u64::MAX)?;
        ensure!(
            res.code == 0,
            "production step {} failed ({})",
            check.name,
            res.code
        )
    }
    Ok(())
}
impl ContextRun<'_> {
    pub fn schedule_update(&self, url: &str) -> Result<()> {
        let r = self.repo;
        if self.run_id <= 0 || r.production_path.is_empty() {
            return Ok(());
        }
        let n = number(url, &r.repository)?;
        let key = format!("production:{}:{n}", r.repository);
        let registered: bool = self.db.conn()?.query_row(
            "SELECT EXISTS(
             SELECT 1
             FROM runs
             WHERE id=? AND issue_number=? AND repository=? AND status='pr-open' AND
                 detail=?)",
            params![self.run_id, self.issue, r.repository, url],
            |r| r.get(0),
        )?;
        if !registered {
            return Ok(());
        }
        if self.cfg.workflow.production.durable_update {
            self.db.enqueue(
                &key,
                &r.repository,
                self.issue,
                "production-update",
                json!({"run_id":self.run_id,"pr_url":url,"policy":policy(*self)}),
                false,
            )?;
        } else if self.db.status(&key).is_err() {
            self.deploy(url)?;
        }
        Ok(())
    }
    pub fn deploy(&self, url: &str) -> Result<Outcome> {
        let r = self.repo;
        let data = self.job.map_or(&V::Null, |j| &j.data);
        if self.job.is_some()
            && (!self.cfg.workflow.production.durable_update || data["policy"] != policy(*self))
        {
            return Err(pause("production policy changed"));
        }
        let registered: bool = self.db.conn()?.query_row(
            "SELECT EXISTS(
             SELECT 1
             FROM runs
             WHERE id=? AND issue_number=? AND repository=? AND status='pr-open' AND
                 detail=?)",
            params![self.run_id, self.issue, r.repository, url],
            |r| r.get(0),
        )?;
        if !registered {
            if data["verified"] == true {
                return Ok(Outcome::Done("production-updated".into()));
            }
            return Err(pause("deployment missing PR registration"));
        }
        let v = r.query(&["pr", "view", url, "--json", "state,baseRefName"])?;
        if v["state"] != "MERGED" || v["baseRefName"] != r.base_branch {
            return Err(pause("PR not merged on the expected branch"));
        }
        self.fence()?;
        let (dest, checkout) = paths(r)?;
        let previous = if data["previous"].is_string() {
            string(&data["previous"]).into()
        } else {
            let head = git(checkout, &["rev-parse", "HEAD"])?;
            self.save("prepared", json!({"previous":head}))?;
            head
        };
        let commit = if data["commit"].is_string() {
            string(&data["commit"]).into()
        } else {
            self.fence()?;
            let rev = sync(r, checkout)?;
            self.save("fast-forwarded", json!({"commit":rev}))?;
            rev
        };
        let unchanged = || -> Result<()> {
            if git(checkout, &["rev-parse", "HEAD"])? != commit {
                return Err(pause("production checkout moved"));
            }
            Ok(())
        };
        unchanged()?;
        if dest != checkout && data["copied"] != true {
            self.fence()?;
            copy_tracked(checkout, dest, &previous, &commit)?;
            self.save("copied", json!({"copied":true}))?;
        }
        for (i, check) in r
            .production_commands
            .iter()
            .enumerate()
            .skip(data["commands_done"].as_u64().unwrap_or(0) as usize)
        {
            self.fence()?;
            unchanged()?;
            execute(r, check, dest)?;
            self.save(&format!("command-{}", i + 1), json!({"commands_done":i+1}))?;
        }
        if self.cfg.workflow.production.verify_after_update {
            for check in &r.health_checks {
                self.fence()?;
                execute(r, check, dest)?;
            }
        }
        unchanged()?;
        self.save("verified", json!({"verified":true}))?;
        self.db.finish(
            self.run_id,
            "production-updated",
            &format!("{url}\n{commit}"),
        )?;
        r.comment(
            self.issue,
            &format!("Production synchronized to {commit}. Configured checks passed."),
        )?;
        Ok(Outcome::Done("production-updated".into()))
    }
    pub fn poll_deployments(&self) -> Result<()> {
        if self.repo.production_path.is_empty() {
            return Ok(());
        }
        let c = self.db.conn()?;
        let mut s = c.prepare(
            "SELECT id, issue_number, detail
             FROM runs
             WHERE repository=? AND status='pr-open'
             AND NOT EXISTS (
             SELECT 1
             FROM durable_workflows
             WHERE kind='production-update' AND json_extract(payload, '$.run_id')=runs.id)",
        )?;
        let rows = s
            .query_map([&self.repo.repository], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, issue, url) in rows {
            let v = self
                .repo
                .query(&["pr", "view", &url, "--json", "state,baseRefName"])?;
            match string(&v["state"]) {
                "CLOSED" => {
                    self.db.finish(id, "pr-closed", &url)?;
                    self.repo.comment(
                        issue,
                        "Pull request closed without merging. Production sync canceled.",
                    )?;
                }
                "MERGED" => {
                    ensure!(
                        v["baseRefName"] == self.repo.base_branch,
                        "unexpected base branch"
                    );
                    Self {
                        run_id: id,
                        issue,
                        ..*self
                    }
                    .schedule_update(&url)?
                }
                _ => (),
            }
        }
        Ok(())
    }
}
