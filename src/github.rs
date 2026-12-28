use crate::{
    config::Repo,
    process::{clip, run},
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value as V};
use std::{collections::HashMap, path::Path, process::Command};

pub fn string(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn list(v: &V) -> &[V] {
    v.as_array().map_or(&[], Vec::as_slice)
}
pub fn label(issue: &V, name: &str) -> bool {
    list(&issue["labels"])
        .iter()
        .any(|l| l["name"] == name || l == name)
}
pub fn number(url: &str, repo: &str) -> Result<i64> {
    let n: i64 = url
        .strip_prefix(&format!("https://github.com/{repo}/pull/"))
        .context("unexpected PR URL")?
        .split(['?', '#', '/'])
        .next()
        .unwrap_or("")
        .parse()?;
    ensure!(n > 0, "invalid PR number");
    Ok(n)
}
impl Repo {
    pub fn cwd(&self) -> &Path {
        Path::new(&self.path)
    }
    fn base_command(&self, exe: &str, path: &Path) -> Command {
        let mut c = Command::new(exe);
        c.current_dir(path)
            .env_remove(crate::telegram::TOKEN_ENV)
            .env_remove("RSI_TOKEN")
            .env_remove("RSI_HOST_TOKEN")
            .env_remove("RSI_REVIEW_TOKEN")
            .env("GH_PROMPT_DISABLED", "1")
            .env("GIT_TERMINAL_PROMPT", "0");
        if !self.github.auth_config_dir.is_empty() {
            c.env("GH_CONFIG_DIR", &self.github.auth_config_dir)
                .env_remove("GH_TOKEN")
                .env_remove("GITHUB_TOKEN");
        }
        c
    }
    pub fn token(&self) -> Result<String> {
        let g = &self.github;
        if !g.token_env.is_empty() {
            let v = std::env::var(&g.token_env)
                .context("missing configured token environment variable")?;
            ensure!(!v.trim().is_empty(), "empty GitHub credential");
            return Ok(v);
        }
        let mut c = self.base_command(&g.gh_executable, self.cwd());
        c.args(["auth", "token", "--hostname", "github.com"]);
        if !g.auth_user.is_empty() {
            c.env_remove("GH_TOKEN")
                .env_remove("GITHUB_TOKEN")
                .args(["--user", &g.auth_user]);
        }
        let out = run(&mut c, "", 60)?;
        ensure!(
            out.code == 0 && !out.text.trim().is_empty(),
            "GitHub login unavailable"
        );
        Ok(out.text.trim().into())
    }
    fn auth(&self, exe: &str, path: &Path) -> Result<Command> {
        let mut cmd = self.base_command(exe, path);
        if !self.github.auth_user.is_empty() || !self.github.token_env.is_empty() {
            cmd.env("GH_TOKEN", self.token()?);
        }
        Ok(cmd)
    }
    pub fn remote(&self, path: &Path, args: &[&str]) -> Result<String> {
        let mut c = self.auth("git", path)?;
        let helper = format!(
            "credential.helper=!'{}' auth git-credential",
            self.github.gh_executable.replace('\'', "'\\''")
        );
        c.args(["-c", "credential.helper=", "-c", &helper])
            .args(args);
        run(&mut c, "", 600)?.checked()
    }
    pub fn gh(&self, args: &[&str]) -> Result<String> {
        let mut c = self.auth(&self.github.gh_executable, self.cwd())?;
        c.args(args);
        if args.first() != Some(&"api") {
            c.args(["--repo", &self.repository]);
        }
        run(&mut c, "", 300)?.checked()
    }
    pub fn query(&self, args: &[&str]) -> Result<V> {
        Ok(serde_json::from_str(&self.gh(args)?)?)
    }
    pub fn issue(&self, n: i64) -> Result<V> {
        let v = self.query(&[
            "issue",
            "view",
            &n.to_string(),
            "--json",
            "number,title,body,url,author,labels,comments,state",
        ])?;
        ensure!(v["number"] == n, "issue mismatch");
        Ok(v)
    }
    pub fn ready_issues(&self, page: u64, page_size: usize) -> Result<Vec<V>> {
        self.issue_page(
            "",
            page,
            page_size,
            &["state=open", &format!("labels={}", self.github.ready_label)],
        )
    }
    pub(crate) fn issue_resource(&self, number: i64) -> Result<V> {
        let issue = self.query(&["api", &format!("repos/{}/issues/{number}", self.repository)])?;
        ensure!(
            issue["number"] == number && issue.get("pull_request").is_none(),
            "expected an issue"
        );
        Ok(issue)
    }
    pub(crate) fn issue_page(
        &self,
        suffix: &str,
        page: u64,
        page_size: usize,
        fields: &[&str],
    ) -> Result<Vec<V>> {
        let endpoint = format!("repos/{}/issues{suffix}", self.repository);
        let page = format!("page={page}");
        let page_size = format!("per_page={page_size}");
        let mut args = vec![
            "api", &endpoint, "--method", "GET", "-F", &page, "-F", &page_size,
        ];
        for field in fields {
            args.extend(["-f", field]);
        }
        let v = self.query(&args)?;
        v.as_array().cloned().context("expected issue data")
    }
    pub fn labels(&self, n: i64, add: &str, remove: &[&str]) -> Result<()> {
        let number = n.to_string();
        let mut a = vec!["issue", "edit", &number];
        if !add.is_empty() {
            a.extend(["--add-label", add]);
        }
        for l in remove {
            a.extend(["--remove-label", l])
        }
        self.gh(&a)?;
        Ok(())
    }
    pub fn comment(&self, n: i64, text: &str) -> Result<()> {
        self.gh(&[
            "issue",
            "comment",
            &n.to_string(),
            "--body",
            &clip(text, 60000),
        ])?;
        Ok(())
    }
    pub fn lifecycle(&self, n: i64) -> Result<V> {
        let fields = if self.github.observe_checks {
            "state,headRefOid,baseRefName,mergeStateStatus,statusCheckRollup,reviews,isDraft"
        } else {
            "state,headRefOid,baseRefName,mergeStateStatus,reviews,isDraft"
        };
        let v = self.query(&["pr", "view", &n.to_string(), "--json", fields])?;
        let mut observation = reduce(&v);
        if !self.github.observe_checks {
            observation["checks"] = json!("unobserved");
        }
        Ok(observation)
    }
    pub fn find(&self, branch: &str) -> Result<Option<V>> {
        let v = self.query(&[
            "pr",
            "list",
            "--head",
            branch,
            "--state",
            "all",
            "--limit",
            "1",
            "--json",
            "number,url,headRefOid,headRefName,baseRefName,state",
        ])?;
        Ok(v.as_array()
            .context("expected list of PRs")?
            .first()
            .cloned())
    }
}
pub fn reduce(v: &V) -> V {
    let checks = list(&v["statusCheckRollup"]);
    let mut status = if checks.is_empty() {
        "pending"
    } else {
        "success"
    };
    for c in checks {
        let conclusion = string(&c["conclusion"]);
        let legacy = string(&c["state"]);
        if matches!(legacy, "ERROR" | "FAILURE")
            || matches!(
                conclusion,
                "ACTION_REQUIRED"
                    | "CANCELLED"
                    | "FAILURE"
                    | "STALE"
                    | "STARTUP_FAILURE"
                    | "TIMED_OUT"
            )
        {
            status = "failure";
            break;
        }
        if !(legacy == "SUCCESS"
            || (c["status"] == "COMPLETED"
                && matches!(conclusion, "SUCCESS" | "NEUTRAL" | "SKIPPED")))
        {
            status = "pending"
        }
    }
    let mut latest = HashMap::new();
    for r in list(&v["reviews"]) {
        let entry = latest
            .entry(string(&r["author"]["login"]))
            .or_insert(("", ""));
        let date = string(&r["submittedAt"]);
        if date >= entry.0 {
            *entry = (date, string(&r["state"]));
        }
    }
    let review = if latest.values().any(|r| r.1 == "CHANGES_REQUESTED") {
        "changes_requested"
    } else if latest.values().any(|r| r.1 == "APPROVED") {
        "approved"
    } else {
        "pending"
    };
    json!({"state":v["state"],"head_sha":v["headRefOid"],"merge_state":v["mergeStateStatus"],"checks":status,"review":review,"draft":v["isDraft"],"base":v["baseRefName"]})
}
pub fn stage(v: &V, prior: &str) -> &'static str {
    if !prior.is_empty() && v["head_sha"] != prior {
        "head_changed"
    } else if v["checks"] == "failure" {
        "ci_failed"
    } else if v["checks"] != "success" && v["checks"] != "unobserved" {
        "awaiting_ci"
    } else if v["review"] == "changes_requested" {
        "review_changes_requested"
    } else if v["draft"] == true {
        "awaiting_ready_for_review"
    } else if matches!(string(&v["merge_state"]), "BEHIND" | "BLOCKED" | "DIRTY") {
        "merge_blocked"
    } else if v["checks"] == "unobserved" {
        "awaiting_merge"
    } else {
        "merge_ready"
    }
}
