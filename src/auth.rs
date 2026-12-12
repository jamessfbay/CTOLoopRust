use crate::config::Config;
use anyhow::{ensure, Context, Result};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
pub fn login(cfg: &Config, list: bool, force: bool, selection: Option<String>) -> Result<()> {
    for (i, r) in cfg.repositories.iter().enumerate() {
        println!("{}) {}  {}", i + 1, r.repository, r.github.auth_user);
    }
    if list {
        return Ok(());
    }
    let selection = match selection {
        Some(s) => s,
        None => {
            let mut s = String::new();
            eprintln!("Select a project number");
            std::io::stdin().read_line(&mut s)?;
            s.trim().to_owned()
        }
    };
    let r = cfg
        .repositories
        .iter()
        .enumerate()
        .find(|(i, r)| r.repository == selection || (i + 1).to_string() == selection)
        .context("unknown project")?
        .1;
    let g = &r.github;
    ensure!(
        !g.auth_config_dir.is_empty(),
        "set github.auth_config_dir before interactive login"
    );
    fs::create_dir_all(&g.auth_config_dir)?;
    fs::set_permissions(&g.auth_config_dir, fs::Permissions::from_mode(0o700))?;
    let gh = || {
        let mut cmd = Command::new(&g.gh_executable);
        cmd.env("GH_CONFIG_DIR", &g.auth_config_dir)
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN");
        cmd
    };
    let who = || -> Result<String> {
        let o = gh().args(["api", "user", "--jq", ".login"]).output()?;
        ensure!(o.status.success(), "GitHub login failed");
        Ok(String::from_utf8(o.stdout)?.trim().into())
    };
    let mut user = who().unwrap_or_default();
    if force || user.is_empty() {
        println!(
            "Starting headless GitHub device authentication for {}.",
            r.repository
        );
        ensure!(
            gh().args([
                "auth",
                "login",
                "--hostname",
                "github.com",
                "--git-protocol",
                "https",
                "--web"
            ])
            .status()?
            .success(),
            "GitHub login failed"
        );
        user = who()?;
    }
    ensure!(
        !user.is_empty() && (g.auth_user.is_empty() || g.auth_user.eq_ignore_ascii_case(&user)),
        "unexpected GitHub account"
    );
    println!("Authentication valid for {} as {user}.", r.repository);
    let path = Path::new(&r.path);
    if !path.join(".git").exists() {
        ensure!(
            !path.exists() || path.read_dir()?.next().is_none(),
            "checkout path is not empty and is not a Git repository"
        );
        println!("Cloning {} into {}.", r.repository, r.path);
        fs::create_dir_all(path.parent().context("missing parent")?)?;
        ensure!(
            gh().args(["repo", "clone", &r.repository, &r.path])
                .status()?
                .success()
                && path.join(".git").exists(),
            "clone failed"
        );
    }
    println!("Git repository ready: {}", r.path);
    let status = || -> Result<bool> {
        Ok(Command::new(&cfg.codex.executable)
            .args(["login", "status"])
            .output()?
            .status
            .success())
    };
    if force || !status()? {
        println!("Starting headless Codex device authentication.");
        ensure!(
            Command::new(&cfg.codex.executable)
                .args(["login", "--device-auth"])
                .status()?
                .success()
                && status()?,
            "Codex login failed"
        );
        println!("Codex authentication saved.");
    } else {
        println!("Codex authentication valid.")
    }
    Ok(())
}
