use crate::{config::Config, process::run};
use anyhow::{anyhow, bail, ensure, Result};
use std::{
    env,
    fs::{File, OpenOptions},
    io::{self, IsTerminal},
    process::Command,
};

const RETRY: &str = "Run `codex login --device-auth` with the configured CLI in a trusted local terminal as the worker user (same CODEX_HOME), then retry.";
const CHECK_FAILED: &str = "Cannot verify headless Codex CLI login. Check codex.executable and run `codex login status` locally as the worker user.";

fn command(cfg: &Config) -> Command {
    let mut cmd = Command::new(&cfg.codex.executable);
    cmd.env_clear();
    for key in ["PATH", "HOME", "CODEX_HOME", "TMPDIR", "LANG", "LC_ALL"] {
        if cfg.repositories.iter().any(|r| r.github.token_env == key) {
            continue;
        }
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.arg("login");
    cmd
}

fn signed_in(cfg: &Config) -> Result<bool> {
    // Both streams may contain credentials. Never propagate diagnostics or use checked().
    let out = run(command(cfg).arg("status"), "", 10).map_err(|_| anyhow!(CHECK_FAILED))?;
    match out.code {
        0 => Ok(true),
        1 if out
            .text
            .lines()
            .chain(out.err.lines())
            .any(|s| s.trim().eq_ignore_ascii_case("not logged in")) =>
        {
            Ok(false)
        }
        _ => bail!(CHECK_FAILED),
    }
}

fn local_terminal() -> Option<File> {
    if !io::stdin().is_terminal()
        || !io::stdout().is_terminal()
        || !io::stderr().is_terminal()
        || [
            "SSH_CLIENT",
            "SSH_CONNECTION",
            "SSH_TTY",
            "CI",
            "TMUX",
            "STY",
        ]
        .iter()
        .any(|key| env::var_os(key).is_some())
    {
        return None;
    }
    // A background job or an unrelated pseudo-terminal must not receive the code.
    let foreground = unsafe { libc::getpgrp() };
    if !(0..=2).all(|fd| unsafe { libc::tcgetpgrp(fd) } == foreground) {
        return None;
    }
    OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .ok()
}

pub(super) fn ensure_login(cfg: &Config, interactive: bool) -> Result<()> {
    ensure_with_terminal(cfg, || interactive.then(local_terminal).flatten())
}

fn ensure_with_terminal(cfg: &Config, terminal: impl FnOnce() -> Option<File>) -> Result<()> {
    if !signed_in(cfg)? {
        let Some(tty) = terminal() else {
            bail!("Headless Codex CLI: not signed in. {RETRY}");
        };
        eprintln!(
            "Headless Codex CLI: open the displayed link and enter the code. Keep it private."
        );
        // Connect the CLI directly to the controlling terminal, never to worker logs.
        let status = command(cfg)
            .arg("--device-auth")
            .stdin(tty.try_clone()?)
            .stdout(tty.try_clone()?)
            .stderr(tty)
            .status()
            .map_err(|_| anyhow!("Cannot start Codex device login. {RETRY}"))?;
        ensure!(status.success(), "Codex device login failed. {RETRY}");
        ensure!(signed_in(cfg)?, "Codex CLI still not signed in. {RETRY}");
    }
    eprintln!("Headless Codex CLI: signed in.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    fn fixture(dir: &std::path::Path, script: &str) -> Result<Config> {
        let exe = dir.join("fake-codex");
        fs::write(
            &exe,
            format!("#!/bin/sh\necho \"$*\" >> \"$0.calls\"\necho secret-out\necho secret-err >&2\n{script}\n"),
        )?;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700))?;
        let mut cfg = Config::default();
        cfg.codex.executable = exe.to_string_lossy().into_owned();
        Ok(cfg)
    }

    fn sink() -> Option<File> {
        Some(
            OpenOptions::new()
                .read(true)
                .write(true)
                .open("/dev/null")
                .unwrap(),
        )
    }

    #[test]
    fn signed_in_never_requests_a_terminal() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = fixture(dir.path(), r#"[ "$*" = "login status" ]"#)?;
        ensure_with_terminal(&cfg, || panic!("unexpected device login"))?;
        assert_eq!(
            fs::read_to_string(dir.path().join("fake-codex.calls"))?,
            "login status\n"
        );
        Ok(())
    }

    #[test]
    fn missing_login_without_terminal_only_returns_instructions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = fixture(dir.path(), "echo 'Not logged in' >&2; exit 1")?;
        for err in [
            ensure_login(&cfg, false),
            ensure_with_terminal(&cfg, || None),
        ] {
            let msg = format!("{:#}", err.unwrap_err());
            assert!(msg.contains("login --device-auth") && !msg.contains("secret"));
        }
        assert_eq!(
            fs::read_to_string(dir.path().join("fake-codex.calls"))?,
            "login status\nlogin status\n"
        );
        Ok(())
    }

    #[test]
    fn failed_status_does_not_prompt_or_expose_diagnostics() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cfg = fixture(dir.path(), "exit 1")?;
        let err = ensure_with_terminal(&cfg, || panic!("unexpected device login")).unwrap_err();
        assert_eq!(format!("{err:#}"), CHECK_FAILED);
        Ok(())
    }

    #[test]
    fn device_login_requires_success_and_verified_status() -> Result<()> {
        for (login, verified) in [
            ("exit 2", false),
            ("exit 0", false),
            (": > \"$0.ok\"", true),
        ] {
            let dir = tempfile::tempdir()?;
            let cfg = fixture(
                dir.path(),
                &format!(
                    r#"
case "$*" in
  "login status") [ -f "$0.ok" ] && exit 0; echo 'Not logged in' >&2; exit 1 ;;
  "login --device-auth") {login} ;;
  *) exit 3 ;;
esac"#
                ),
            )?;
            let result = ensure_with_terminal(&cfg, sink);
            assert_eq!(result.is_ok(), verified);
            if let Err(err) = result {
                assert!(!format!("{err:#}").contains("secret"));
            }
            let calls = fs::read_to_string(dir.path().join("fake-codex.calls"))?;
            assert!(calls.starts_with("login status\nlogin --device-auth\n"));
            if login != "exit 2" {
                assert!(calls.ends_with("login status\n"));
            }
        }
        Ok(())
    }
}
