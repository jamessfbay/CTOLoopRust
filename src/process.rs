use crate::config::{Check, Repo};
use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

pub fn hash(s: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(s.as_ref()))
}
pub fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
pub fn tail(s: &str, n: usize) -> String {
    let i = s
        .char_indices()
        .rev()
        .nth(n.saturating_sub(1))
        .map_or(0, |x| x.0);
    s[i..].to_owned()
}
pub struct Output {
    pub text: String,
    pub code: i32,
    pub err: String,
}
impl Output {
    pub fn checked(self) -> Result<String> {
        ensure!(
            self.code == 0,
            "command exited {}: {}",
            self.code,
            tail(&self.err, 1200)
        );
        Ok(self.text.trim_end().to_string())
    }
}
fn read(f: &mut File) -> Result<String> {
    f.rewind()?;
    let mut b = vec![];
    f.take(32 * 1024 * 1024 + 1).read_to_end(&mut b)?;
    ensure!(
        b.len() <= 32 * 1024 * 1024,
        "command output exceeded 32 MiB"
    );
    Ok(String::from_utf8_lossy(&b).into_owned())
}
pub fn run(c: &mut Command, input: &str, timeout: u64) -> Result<Output> {
    run_cancellable(c, input, timeout, &|| false)
}

/// Timeout returns status 124 as in run(); cancellation returns an error.
pub fn run_cancellable(
    c: &mut Command,
    input: &str,
    timeout: u64,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Output> {
    run_observed(c, input, timeout, cancelled, |_, _| {})
}

pub(crate) fn run_observed(
    c: &mut Command,
    input: &str,
    timeout: u64,
    cancelled: &(dyn Fn() -> bool + Sync),
    mut observe: impl FnMut(&File, bool),
) -> Result<Output> {
    ensure!(!cancelled(), "command cancelled");
    c.env_remove("CTOLOOP_READY_FILE");
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(crate::rsi::is_host_token_env) {
            c.env_remove(name);
        }
    }
    // Anonymous files keep verbose subprocesses from blocking on full pipes.
    let mut stdin = tempfile::tempfile()?;
    stdin.write_all(input.as_bytes())?;
    stdin.rewind()?;
    let mut out = tempfile::tempfile()?;
    let mut err = tempfile::tempfile()?;
    let child = c
        .stdin(stdin)
        .stdout(out.try_clone()?)
        .stderr(err.try_clone()?)
        .process_group(0)
        .spawn()
        .with_context(|| format!("start {:?}", c.get_program()))?;
    let mut group = ProcessGroup {
        child,
        reaped: false,
    };
    let t = Instant::now();
    let mut last_poll = t;
    let code = loop {
        if cancelled() {
            drop(group);
            observe(&out, true);
            bail!("command cancelled");
        }
        if let Some(s) = group.child.try_wait()? {
            group.reaped = true;
            break s.code().unwrap_or(-1);
        }
        if t.elapsed() >= Duration::from_secs(timeout) {
            break 124;
        }
        if last_poll.elapsed() >= Duration::from_millis(400) {
            observe(&out, false);
            last_poll = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    drop(group);
    // Short-lived processes and the last partial poll still have events.
    observe(&out, true);
    Ok(Output {
        text: read(&mut out)?,
        err: read(&mut err)?,
        code,
    })
}

// Reap on every early return, including cancellation and polling errors.
pub(crate) struct ProcessGroup {
    pub(crate) child: std::process::Child,
    pub(crate) reaped: bool,
}
impl Drop for ProcessGroup {
    fn drop(&mut self) {
        if !self.reaped {
            // process_group(0) makes the still-unreaped child the group leader.
            unsafe {
                libc::kill(-(self.child.id() as i32), libc::SIGKILL);
            }
            let _ = self.child.wait();
        }
    }
}

pub fn clean(exe: &str, cwd: &Path, repo: &Repo) -> Command {
    let mut c = Command::new(exe);
    c.current_dir(cwd);
    for k in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_CONFIG_DIR",
        "CTOLOOP_CONTROL_GITHUB_TOKEN",
        crate::telegram::TOKEN_ENV,
        "RSI_TOKEN",
        "RSI_HOST_TOKEN",
        "RSI_REVIEW_TOKEN",
        &repo.github.token_env,
    ] {
        if !k.is_empty() {
            c.env_remove(k);
        }
    }
    c
}
pub fn git(path: &Path, args: &[&str]) -> Result<String> {
    run(Command::new("git").current_dir(path).args(args), "", 300)?.checked()
}
pub fn freeze(path: &Path, checks: &[Check]) -> Result<Vec<Check>> {
    let mut result = checks.to_owned();
    for c in &mut result {
        if !c.expand_globs {
            continue;
        }
        let mut argv = vec![];
        for arg in &c.argv {
            if arg.contains(['*', '?', '[']) {
                let pat = path.join(arg);
                let mut names = vec![];
                for f in glob::glob(pat.to_str().context("invalid glob")?)? {
                    let p = f?;
                    names.push(
                        p.strip_prefix(path)
                            .unwrap_or(&p)
                            .to_string_lossy()
                            .into_owned(),
                    )
                }
                ensure!(!names.is_empty(), "unmatched glob for {}", c.name);
                names.sort();
                argv.extend(names)
            } else {
                argv.push(arg.clone())
            }
        }
        c.argv = argv;
        c.expand_globs = false;
    }
    Ok(result)
}
pub fn command(check: &Check, path: &Path, repo: &Repo, timeout: u64) -> Result<Output> {
    let mut c = clean(&check.argv[0], path, repo);
    c.args(&check.argv[1..]);
    let mut res = run(&mut c, "", timeout.min(check.timeout_seconds))?;
    res.text.push_str(&res.err);
    Ok(res)
}
pub fn origin(path: &Path, repo: &Repo) -> Result<()> {
    origin_url(path, repo).map(|_| ())
}

pub(crate) fn origin_url(path: &Path, repo: &Repo) -> Result<String> {
    let url = git(path, &["remote", "get-url", "origin"])?;
    let expected = repo.repository.to_lowercase();
    let normalized = url
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .to_lowercase();
    for prefix in [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ] {
        if normalized.strip_prefix(prefix) == Some(expected.as_str()) {
            return Ok(url);
        }
    }
    bail!("origin does not match configured GitHub repository")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_removes_control_token() {
        let cmd = clean("git", Path::new("."), &Repo::default());
        assert!(cmd
            .get_envs()
            .any(|(name, value)| { name == "CTOLOOP_CONTROL_GITHUB_TOKEN" && value.is_none() }));
    }

    #[test]
    fn cancellation_prevents_spawn_and_interrupts_running_commands() -> Result<()> {
        let mut missing = Command::new("/nonexistent/ctoloop");
        let err = run_cancellable(&mut missing, "", 5, &|| true)
            .err()
            .unwrap();
        assert_eq!(err.to_string(), "command cancelled");

        let tmp = tempfile::tempdir()?;
        let ready = tmp.path().join("ready");
        let mut cmd = Command::new("/bin/sh");
        cmd.current_dir(tmp.path())
            .args(["-c", "sleep 10 & : > ready; wait"]);
        let err = run_cancellable(&mut cmd, "", 5, &|| ready.exists())
            .err()
            .unwrap();
        assert_eq!(err.to_string(), "command cancelled");
        Ok(())
    }
}
