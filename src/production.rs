use crate::{
    agent::ContextRun,
    config::{Check, Repo},
    db::pause,
    github::{number, string},
    process::{command, freeze, git, hash, origin, run},
    queue::Outcome,
};
use anyhow::{ensure, Context, Result};
use rusqlite::params;
use serde_json::{json, Value as V};
use std::{
    collections::BTreeSet,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
};

fn entry(root: &Path, name: &Path) -> Result<Option<fs::Metadata>> {
    let mut dest = root.to_path_buf();
    let mut parts = name.components().peekable();
    while let Some(part) = parts.next() {
        dest.push(part);
        let meta = match fs::symlink_metadata(&dest) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        ensure!(
            !meta.is_symlink(),
            "symbolic link in production path {:?}",
            dest
        );
        if parts.peek().is_none() {
            return Ok(Some(meta));
        }
        if !meta.is_dir() {
            return Ok(None);
        }
    }
    Ok(None)
}

fn tracked(checkout: &Path, revision: &str, regular_only: bool) -> Result<BTreeSet<PathBuf>> {
    git(checkout, &["ls-tree", "-rz", "--full-tree", revision])?
        .split_terminator('\0')
        .map(|row| {
            let (info, name) = row.split_once('\t').context("invalid tracked file entry")?;
            ensure!(crate::config::relative(name), "unsafe tracked path");
            ensure!(
                !regular_only || info.starts_with("100644 ") || info.starts_with("100755 "),
                "only regular files are supported: {name}"
            );
            Ok(PathBuf::from(name))
        })
        .collect()
}

fn directories(files: &BTreeSet<PathBuf>) -> BTreeSet<&Path> {
    files
        .iter()
        .flat_map(|file| {
            file.ancestors()
                .skip(1)
                .filter(|p| !p.as_os_str().is_empty())
        })
        .collect()
}

fn replace_directory(
    dest: &Path,
    path: &Path,
    tracked_dirs: &BTreeSet<&Path>,
    retiring: &BTreeSet<&Path>,
    dirs: &mut Vec<(PathBuf, fs::Permissions)>,
) -> Result<()> {
    ensure!(
        tracked_dirs.contains(path),
        "untracked path blocks production file {:?}",
        path
    );
    let meta = fs::symlink_metadata(dest.join(path))?;
    ensure!(meta.is_dir(), "production directory blocked by {:?}", path);
    for child in fs::read_dir(dest.join(path))? {
        let child = path.join(child?.file_name());
        if !retiring.contains(child.as_path()) {
            replace_directory(dest, &child, tracked_dirs, retiring, dirs)?;
        }
    }
    dirs.push((path.to_owned(), meta.permissions()));
    Ok(())
}

pub fn copy_tracked(checkout: &Path, dest: &Path, previous: &str, commit: &str) -> Result<()> {
    let old = tracked(checkout, previous, false)?;
    let new = tracked(checkout, commit, true)?;
    let old_dirs = directories(&old);
    let new_dirs = directories(&new);
    let mut retiring = BTreeSet::new();
    for path in old.difference(&new) {
        if let Some(meta) = entry(dest, path)? {
            if meta.is_dir() && new_dirs.contains(path.as_path()) {
                continue;
            }
            ensure!(meta.is_file(), "refusing to remove non-file {:?}", path);
            retiring.insert(path.as_path());
        }
    }
    for path in &new_dirs {
        if let Some(meta) = entry(dest, path)? {
            ensure!(
                meta.is_dir() || retiring.contains(path),
                "production directory blocked by {:?}",
                path
            );
        }
    }
    let mut backups = retiring.clone();
    let mut obsolete_dirs = vec![];
    for path in &new {
        if let Some(meta) = entry(dest, path)? {
            if meta.is_dir() {
                replace_directory(dest, path, &old_dirs, &retiring, &mut obsolete_dirs)?;
            } else {
                ensure!(meta.is_file(), "production file blocked by {:?}", path);
                backups.insert(path.as_path());
            }
        }
    }

    // Materialize the pinned tree and preflight the layout before changing live paths.
    let staging = tempfile::tempdir_in(dest)?;
    let files = staging.path().join("files");
    fs::create_dir(&files)?;
    let mut git = Command::new("git");
    git.current_dir(checkout)
        .env("GIT_INDEX_FILE", staging.path().join("index"));
    run(git.args(["read-tree", commit]), "", 300)?.checked()?;
    let prefix = format!("--prefix={}/", files.display());
    let mut git = Command::new("git");
    git.current_dir(checkout)
        .env("GIT_INDEX_FILE", staging.path().join("index"));
    run(git.args(["checkout-index", "--all", &prefix]), "", 300)?.checked()?;

    let mut saved = vec![];
    let mut removed_dirs = vec![];
    let mut created_dirs = vec![];
    let mut installed = vec![];
    let result = (|| -> Result<()> {
        for (i, path) in backups.into_iter().enumerate() {
            let backup = staging.path().join(format!("backup-{i}"));
            fs::rename(dest.join(path), &backup)?;
            saved.push((path, backup));
        }
        for (path, permissions) in obsolete_dirs {
            fs::remove_dir(dest.join(&path))?;
            removed_dirs.push((path, permissions));
        }
        for path in new_dirs {
            let target = dest.join(path);
            if !target.is_dir() {
                fs::create_dir(&target)?;
                created_dirs.push(target);
            }
        }
        for path in &new {
            let target = dest.join(path);
            fs::rename(files.join(path), &target)?;
            installed.push(target);
        }
        Ok(())
    })();
    if let Err(error) = result {
        let restore = (|| -> std::io::Result<()> {
            for path in installed {
                fs::remove_file(path)?;
            }
            for path in created_dirs.into_iter().rev() {
                fs::remove_dir(path)?;
            }
            for (path, permissions) in removed_dirs.into_iter().rev() {
                let target = dest.join(path);
                fs::create_dir(&target)?;
                fs::set_permissions(target, permissions)?;
            }
            for (path, backup) in saved {
                fs::rename(backup, dest.join(path))?;
            }
            Ok(())
        })();
        if let Err(restore_error) = restore {
            let backup = staging.keep();
            return Err(error.context(format!(
                "production copy and restore failed ({restore_error}); backups at {:?}",
                backup
            )));
        }
        return Err(error);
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
fn paths(r: &Repo) -> Result<(&Path, &Path, fs::File)> {
    let dest = Path::new(&r.production_path);
    ensure!(
        !r.production_path.is_empty() && dest.is_dir(),
        "missing production destination"
    );
    let lock = fs::File::open(dest)?;
    lock.try_lock().context("production destination is busy")?;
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
    Ok((dest, checkout, lock))
}
fn fetch_target(r: &Repo, path: &Path) -> Result<String> {
    r.remote(path, &["fetch", "origin", &r.base_branch])?;
    let target = git(path, &["rev-parse", &format!("origin/{}", r.base_branch)])?;
    git(path, &["merge-base", "--is-ancestor", "HEAD", &target])
        .context("production cannot fast-forward to origin")?;
    Ok(target)
}
pub fn manual(r: &Repo) -> Result<String> {
    let (dest, checkout, _lock) = paths(r)?;
    let prior = git(checkout, &["rev-parse", "HEAD"])?;
    let commit = fetch_target(r, checkout)?;
    if dest != checkout {
        copy_tracked(checkout, dest, &prior, &commit)?;
    }
    git(checkout, &["merge", "--ff-only", &commit])?;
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
        if self.job.is_some() {
            let production = &self.cfg.workflow.production;
            if !production.durable_update
                || (data["policy"] != policy(*self)
                    && data["policy"]
                        != crate::legacy::production(r, production.verify_after_update))
            {
                return Err(pause("production policy changed"));
            }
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
        let (dest, checkout, _lock) = paths(r)?;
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
            let rev = fetch_target(r, checkout)?;
            self.save("target-selected", json!({"commit":rev}))?;
            rev
        };
        let head = git(checkout, &["rev-parse", "HEAD"])?;
        if head != previous && head != commit {
            return Err(pause("production checkout moved"));
        }
        self.fence()?;
        if dest != checkout && data["copied"] != true {
            copy_tracked(checkout, dest, &previous, &commit)?;
        }
        if head != commit {
            git(checkout, &["merge", "--ff-only", &commit])?;
        }
        if data["copied"] != true {
            self.save("synchronized", json!({"copied":true}))?;
        }
        let unchanged = || -> Result<()> {
            if git(checkout, &["rev-parse", "HEAD"])? != commit {
                return Err(pause("production checkout moved"));
            }
            Ok(())
        };
        unchanged()?;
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
        let has_target = !self.repo.production_path.is_empty();
        let c = self.db.conn()?;
        let mut s = c.prepare(
            "SELECT id, issue_number, detail
             FROM runs
             WHERE repository=? AND status='pr-open'
             AND NOT EXISTS (
             SELECT 1
             FROM durable_workflows
             WHERE json_extract(payload, '$.run_id')=runs.id AND (
                 kind='production-update' OR
                 (NOT ?2 AND kind='pr-lifecycle' AND status IN ('pending', 'running', 'waiting'))
             ))",
        )?;
        let rows = s
            .query_map(params![self.repo.repository, has_target], |r| {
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
                    if !has_target {
                        self.db.finish(id, "pr-merged", &url)?;
                        continue;
                    }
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
