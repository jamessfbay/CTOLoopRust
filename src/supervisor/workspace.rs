use crate::{
    config::Repo,
    delivery::check_paths,
    process::{clip, freeze, run_cancellable},
};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    env, fs,
    io::Read,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    process::Command,
    time::Instant,
};

struct Run<'a> {
    start: Instant,
    timeout: u64,
    cancelled: &'a (dyn Fn() -> bool + Sync),
}

// Keep the operator's tool search path, not credentials, Git overrides or loader flags.
fn local(exe: &str, cwd: &Path) -> Result<Command> {
    let path = env::var_os("PATH").context("missing PATH")?;
    let path = env::join_paths(env::split_paths(&path).filter(|p| p.is_absolute()))?;
    ensure!(!path.is_empty(), "missing absolute tool path");
    let mut cmd = Command::new(exe);
    cmd.current_dir(cwd)
        .env_clear()
        .env("PATH", path)
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        .env("CARGO_NET_OFFLINE", "true");
    Ok(cmd)
}

impl Run<'_> {
    fn remaining(&self) -> Result<u64> {
        ensure!(!(self.cancelled)(), "verification cancelled");
        let left = self.timeout.saturating_sub(self.start.elapsed().as_secs());
        ensure!(left > 0, "workspace timeout");
        Ok(left)
    }

    fn git(&self, cwd: &Path, args: &[&str]) -> Result<String> {
        let mut cmd = local("git", cwd)?;
        cmd.args([
            "--no-optional-locks",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
        ])
        .args(args);
        let out = run_cancellable(&mut cmd, "", self.remaining()?, self.cancelled)?;
        ensure!(out.code == 0, "git {} exited {}", args[0], out.code);
        // The process helper decodes stdout lossily. Never resolve ambiguous filenames.
        ensure!(
            !out.text.contains(char::REPLACEMENT_CHARACTER),
            "invalid Git output"
        );
        Ok(out.text)
    }
}

struct Checkout {
    common: PathBuf,
    admin: PathBuf,
    head: String,
}

fn checkout(run: &Run, cwd: &Path) -> Result<Checkout> {
    let info = run.git(
        cwd,
        &[
            "rev-parse",
            "--show-toplevel",
            "--git-common-dir",
            "--absolute-git-dir",
            "--verify",
            "HEAD^{commit}",
        ],
    )?;
    let lines: Vec<_> = info.lines().collect();
    ensure!(
        lines.len() == 4 && Path::new(lines[0]) == cwd,
        "expected Git checkout root"
    );
    Ok(Checkout {
        common: cwd.join(lines[1]).canonicalize()?,
        admin: Path::new(lines[2]).canonicalize()?,
        head: lines[3].to_owned(),
    })
}

// Resolve existing ancestors before creating anything, including aliases such as /tmp.
fn resolve(path: &Path) -> Result<PathBuf> {
    ensure!(
        path.is_absolute() && !path.components().any(|c| c == Component::ParentDir),
        "unsafe workspace path"
    );
    let mut parent = path;
    while !parent.try_exists()? {
        parent = parent.parent().context("invalid workspace root")?;
    }
    Ok(parent.canonicalize()?.join(path.strip_prefix(parent)?))
}

fn workspace_root(repo: &Repo, source: &Checkout, create: bool) -> Result<PathBuf> {
    let configured = Path::new(&repo.worktree_root);
    let root = resolve(configured)?;
    for path in [
        &repo.path,
        &repo.production_path,
        &repo.production_checkout_path,
    ] {
        if !path.is_empty() {
            let protected = resolve(Path::new(path))?;
            ensure!(
                !root.starts_with(&protected) && !protected.starts_with(&root),
                "worktree root overlaps checkout"
            );
        }
    }
    ensure!(
        !root.starts_with(&source.common) && !source.common.starts_with(&root),
        "worktree root overlaps Git metadata"
    );
    if create {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&root)?;
    }
    let meta = configured.symlink_metadata()?;
    ensure!(
        meta.is_dir()
            && meta.uid() == unsafe { libc::geteuid() }
            && meta.mode() & 0o022 == 0
            && configured.canonicalize()? == root,
        "unsafe worktree root"
    );
    Ok(root)
}

fn validate(run: &Run, source: &Checkout, cwd: &Path) -> Result<()> {
    ensure!(
        cwd.symlink_metadata()?.is_dir() && cwd.join(".git").symlink_metadata()?.is_file(),
        "expected linked worktree"
    );
    let work = checkout(run, cwd)?;
    // Check both directions: a copied .git file can point to a sibling's index.
    ensure!(
        work.common == source.common
            && work.admin != source.admin
            && work.admin.parent() == Some(source.common.join("worktrees").as_path()),
        "worktree belongs to another checkout"
    );
    let link = fs::read_to_string(work.admin.join("gitdir"))?;
    ensure!(
        work.admin
            .join(link.trim_end_matches('\n'))
            .canonicalize()?
            == cwd.join(".git")
            && work.admin.join("index").symlink_metadata()?.is_file(),
        "invalid worktree registration or index"
    );
    ensure!(
        run.git(cwd, &["rev-parse", "--symbolic-full-name", "HEAD"])?
            .trim()
            == "HEAD"
            && work.head == source.head,
        "expected detached worktree at local HEAD"
    );
    for marker in [
        "MERGE_HEAD",
        "REBASE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-apply",
        "rebase-merge",
        "sequencer",
        "index.lock",
    ] {
        ensure!(
            !work.admin.join(marker).try_exists()?,
            "Git operation in progress"
        );
    }
    Ok(())
}

pub fn prepare(repo: &Repo, issue: i64) -> Result<PathBuf> {
    ensure!(issue > 0, "invalid issue");
    let run = Run {
        start: Instant::now(),
        timeout: 300,
        cancelled: &|| false,
    };
    let src = Path::new(&repo.path).canonicalize()?;
    let source = checkout(&run, &src)?;
    let root = workspace_root(repo, &source, true)?;
    let guard = fs::File::open(&root)?;
    guard.lock()?;
    let cwd = root.join(format!("issue-{issue}"));
    if !cwd.is_symlink() && !cwd.try_exists()? {
        run.git(
            &src,
            &[
                "worktree",
                "add",
                "--detach",
                cwd.to_str().context("invalid worktree path")?,
                &source.head,
            ],
        )?;
    }
    validate(&run, &source, &cwd)?;
    Ok(cwd)
}

fn snapshot(run: &Run, repo: &Repo, cwd: &Path) -> Result<String> {
    let source = checkout(run, &Path::new(&repo.path).canonicalize()?)?;
    let root = workspace_root(repo, &source, false)?;
    let issue = cwd
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("issue-"))
        .and_then(|s| s.parse::<i64>().ok())
        .context("invalid issue worktree")?;
    ensure!(
        issue > 0 && cwd == root.join(format!("issue-{issue}")),
        "unexpected worktree path"
    );
    validate(run, &source, cwd)?;

    let index = run.git(cwd, &["ls-files", "--stage", "-v", "-z"])?;
    ensure!(
        index.split_terminator('\0').all(|s| s.starts_with("H ")),
        "unmerged or hidden index entries"
    );
    let status = run.git(
        cwd,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
    )?;
    let mut files = Vec::new();
    let mut paths = Vec::new();
    for entry in status.split_terminator('\0') {
        let path = entry.get(3..).context("invalid Git status")?;
        ensure!(crate::config::relative(path), "unsafe changed path");
        paths.push(path.to_owned());
        if !entry[..2].contains('D') {
            files.push(cwd.join(path));
        }
    }
    check_paths(&paths, &[".".into()], &[], &repo.frozen_paths)?;
    // A new ignore rule must not hide a replacement validator from status.
    if !repo.frozen_paths.is_empty() {
        let mut args = vec!["ls-files", "--others", "-z", "--"];
        args.extend(repo.frozen_paths.iter().map(String::as_str));
        ensure!(
            run.git(cwd, &args)?.is_empty(),
            "untracked file in frozen paths"
        );
    }

    // Include staged object IDs and modes, then hash actual bytes (including new files).
    let mut hash = Sha256::new();
    hash.update(source.head);
    hash.update(index);
    hash.update([0]);
    hash.update(status);
    hash.update([0]);
    let mut buf = [0; 65536];
    for path in files {
        run.remaining()?;
        let meta = path.symlink_metadata()?;
        hash.update(meta.mode().to_be_bytes());
        hash.update(meta.len().to_be_bytes());
        if meta.is_symlink() {
            hash.update(fs::read_link(path)?.as_os_str().as_encoded_bytes());
        } else {
            ensure!(meta.is_file(), "unsupported worktree entry");
            let mut file = fs::File::options()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(path)?;
            loop {
                run.remaining()?;
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
            }
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

#[cfg(test)]
fn verify(
    repo: &Repo,
    cwd: &Path,
    timeout: u64,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<String> {
    verify_observed(repo, cwd, timeout, cancelled, |_, _, _| {})
}

pub(super) fn verify_observed(
    repo: &Repo,
    cwd: &Path,
    timeout: u64,
    cancelled: &(dyn Fn() -> bool + Sync),
    mut observe: impl FnMut(usize, &str, Option<(i32, u128)>),
) -> Result<String> {
    let run = Run {
        start: Instant::now(),
        timeout,
        cancelled,
    };
    ensure!(!repo.validation.is_empty(), "missing validation");
    let mut names = HashSet::new();
    for check in &repo.validation {
        ensure!(
            !check.name.trim().is_empty()
                && !check.name.chars().any(char::is_control)
                && names.insert(&check.name)
                && check.timeout_seconds > 0
                && check
                    .argv
                    .first()
                    .is_some_and(|s| !(s.trim().is_empty()
                        || check.expand_globs && s.contains(['*', '?', '[']))),
            "invalid validation configuration"
        );
    }
    let digest = snapshot(&run, repo, cwd)?;
    let checks = freeze(cwd, &repo.validation)?;
    let mut passed = Vec::new();
    for (i, check) in checks.into_iter().enumerate() {
        let mut cmd = local(&check.argv[0], cwd)?;
        cmd.args(&check.argv[1..]);
        let started = Instant::now();
        observe(i + 1, &check.name, None);
        let out = run_cancellable(
            &mut cmd,
            "",
            run.remaining()?.min(check.timeout_seconds),
            cancelled,
        )?;
        observe(
            i + 1,
            &check.name,
            Some((out.code, started.elapsed().as_millis())),
        );
        ensure!(out.code != 124, "validation {} timed out", check.name);
        ensure!(
            out.code == 0,
            "validation {} exited {}",
            check.name,
            out.code
        );
        ensure!(
            snapshot(&run, repo, cwd)? == digest,
            "validation changed the worktree"
        );
        passed.push(check.name);
    }
    run.remaining()?;
    Ok(format!(
        "sha256={digest} passed={}",
        clip(&passed.join(", "), 320)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Check;
    use std::os::unix::fs::symlink;

    fn check(argv: &[&str]) -> Check {
        Check {
            name: "unit".into(),
            argv: argv.iter().map(|s| s.to_string()).collect(),
            ..Check::default()
        }
    }

    fn fixture() -> Result<(tempfile::TempDir, Repo)> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let src = root.join("src");
        fs::create_dir(&src)?;
        // Seed two revisions entirely in the temporary repository, without an index.
        let git = |args: &[&str], input: &str| -> Result<()> {
            crate::process::run(local("git", &src)?.args(args), input, 10)?.checked()?;
            Ok(())
        };
        git(&["init"], "")?;
        git(&["symbolic-ref", "HEAD", "refs/heads/main"], "")?;
        git(&["fast-import", "--quiet"], concat!(
            "commit refs/heads/main\ncommitter Test <t@example.org> 1000000000 +0000\ndata 4\nbase\n",
            "M 100644 inline tracked\ndata 4\nbase\n\n",
            "commit refs/heads/main\ncommitter Test <t@example.org> 1000000001 +0000\ndata 3\ntip\n\n",
        ))?;
        let repo = Repo {
            path: src.display().to_string(),
            worktree_root: root.join("work").display().to_string(),
            validation: vec![check(&["test", "-f", "tracked"])],
            ..Repo::default()
        };
        Ok((dir, repo))
    }

    #[test]
    fn reuses_only_the_same_detached_base_and_preserves_edits() -> Result<()> {
        let (_dir, repo) = fixture()?;
        let path = prepare(&repo, 1)?;
        fs::write(path.join("tracked"), "local")?;
        assert_eq!(prepare(&repo, 1)?, path);
        assert_eq!(
            fs::read_to_string(prepare(&repo, 2)?.join("tracked"))?,
            "base"
        );
        let run = Run {
            start: Instant::now(),
            timeout: 10,
            cancelled: &|| false,
        };
        run.git(Path::new(&repo.path), &["update-ref", "HEAD", "HEAD^"])?;
        assert!(prepare(&repo, 1).is_err());
        assert!(verify(&repo, &path, 10, &|| false).is_err());
        assert_eq!(fs::read_to_string(path.join("tracked"))?, "local");
        Ok(())
    }

    #[test]
    fn rejects_overlap_symlinks_and_foreign_worktrees() -> Result<()> {
        let (_dir, mut repo) = fixture()?;
        let (_other, foreign) = fixture()?;
        let cwd = prepare(&repo, 1)?;
        let root = Path::new(&repo.worktree_root);
        symlink(&cwd, root.join("issue-2"))?;
        assert!(prepare(&repo, 2).is_err());
        repo.worktree_root = format!("{}/nested", repo.path);
        assert!(prepare(&repo, 1).is_err());
        assert!(!Path::new(&repo.worktree_root).exists());
        prepare(&foreign, 1)?;
        repo.worktree_root = foreign.worktree_root;
        assert!(prepare(&repo, 1).is_err());
        Ok(())
    }

    #[test]
    fn receipt_binds_tracked_and_untracked_bytes_and_redacts_output() -> Result<()> {
        let (_dir, mut repo) = fixture()?;
        let cwd = prepare(&repo, 3)?;
        repo.validation.push(Check {
            name: "literal".into(),
            ..check(&["printf", "%s", "PRIVATE"])
        });
        let receipt = || verify(&repo, &cwd, 10, &|| false);
        let initial = receipt()?;
        assert!(initial.contains("unit, literal") && !initial.contains("PRIVATE"));
        fs::write(cwd.join("tracked"), "edit")?;
        let changed = receipt()?;
        assert_ne!(changed, initial);
        let file = cwd.join("new file\nwith newline");
        fs::write(&file, [0, 255])?;
        let added = receipt()?;
        assert_ne!(added, changed);
        fs::write(file, [0, 254])?;
        assert_ne!(receipt()?, added);
        Ok(())
    }

    #[test]
    fn blocks_frozen_changes_before_checks_and_detects_validator_writes() -> Result<()> {
        let (_dir, mut repo) = fixture()?;
        let cwd = prepare(&repo, 4)?;
        repo.validation = vec![check(&["touch", "ran"])];
        repo.frozen_paths = vec!["*.rs".into()];
        fs::write(cwd.join("gate.rs"), "changed")?;
        assert!(verify(&repo, &cwd, 10, &|| false).is_err());
        assert!(!cwd.join("ran").exists());
        fs::write(cwd.join(".gitignore"), "gate.rs\n")?;
        assert!(verify(&repo, &cwd, 10, &|| false).is_err());
        assert!(!cwd.join("ran").exists());
        repo.frozen_paths.clear();
        assert!(verify(&repo, &cwd, 10, &|| false).is_err());
        assert!(cwd.join("ran").exists());
        Ok(())
    }

    #[test]
    fn requires_checks_honors_cancellation_and_does_not_echo_diagnostics() -> Result<()> {
        let (_dir, mut repo) = fixture()?;
        let cwd = prepare(&repo, 5)?;
        assert!(verify(&repo, &cwd, 10, &|| true).is_err());
        assert!(verify(&repo, &cwd, 0, &|| false).is_err());
        repo.validation.clear();
        assert!(verify(&repo, &cwd, 10, &|| false).is_err());
        repo.validation.push(check(&["cat", "PRIVATE"]));
        let err = verify(&repo, &cwd, 10, &|| false).unwrap_err();
        assert!(err.to_string().contains("unit") && !format!("{err:#}").contains("PRIVATE"));
        Ok(())
    }
}
