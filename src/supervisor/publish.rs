//! Explicit operator releases. Never run a command or use a destination supplied by a model.
use super::{control, Config, Service};
use crate::{
    config::Repo,
    process::{clean, hash, origin_url, run},
};
use anyhow::{ensure, Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Default, Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    pub repository: String,
    pub host: String,
    pub port: Option<std::num::NonZeroU16>,
    pub user: String,
    pub destination: String,
    pub identity_file: PathBuf,
    pub github_main: bool,
}

impl Settings {
    pub fn validate(&self, cfg: &Config) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        ensure!(
            cfg.supervisor.direct_master,
            "publishing requires a single direct master"
        );
        cfg.repo(Some(&self.repository))?;
        let safe = |s: &str| {
            !s.is_empty()
                && !s.starts_with('-')
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        };
        ensure!(
            safe(&self.user)
                && safe(&self.host)
                && self.identity_file.is_absolute()
                && self.destination.starts_with('/')
                && self.destination.ends_with('/')
                && self
                    .destination
                    .trim_matches('/')
                    .split('/')
                    .all(|s| safe(s) && s != "." && s != ".."),
            "invalid fixed publication target"
        );
        Ok(())
    }
    fn target(&self) -> String {
        format!("{}@{}:{}", self.user, self.host, self.destination)
    }
    fn ssh_port(&self) -> u16 {
        self.port.map_or(22, std::num::NonZeroU16::get)
    }
    pub fn landing(&self, cfg: &Config) -> Result<PathBuf> {
        let base = Path::new(&cfg.repo(Some(&self.repository))?.path).canonicalize()?;
        let dir = base.join("landing");
        ensure!(
            dir.is_dir() && dir.canonicalize()? == dir,
            "landing must be a real checkout directory"
        );
        Ok(dir)
    }
}

mod tool;
pub use tool::serve_tool;
pub(super) use tool::Tool;

struct Site {
    snapshot: tempfile::TempDir,
    files: Vec<(String, String)>,
}

fn collect(
    dir: &Path,
    stage: &Path,
    prefix: &str,
    files: &mut Vec<(String, String)>,
) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("invalid filename"))?;
        if name.starts_with('.') || name.ends_with(".test.mjs") {
            continue;
        }
        let kind = entry.file_type()?;
        ensure!(!kind.is_symlink(), "landing 包含符号链接");
        if kind.is_dir() {
            if name == "assets" && prefix.is_empty() {
                fs::create_dir(stage.join("assets"))?;
                fs::set_permissions(stage.join("assets"), fs::Permissions::from_mode(0o755))?;
                collect(&entry.path(), &stage.join("assets"), "assets/", files)?;
            }
            continue;
        }
        if !kind.is_file()
            || !matches!(
                name.rsplit_once('.').map(|(_, ext)| ext),
                Some(
                    "html"
                        | "css"
                        | "js"
                        | "json"
                        | "png"
                        | "jpg"
                        | "jpeg"
                        | "svg"
                        | "webp"
                        | "woff2"
                        | "ico"
                        | "mp4"
                        | "vtt"
                )
            )
        {
            continue;
        }
        let data = fs::read(entry.path())?;
        if let Ok(text) = std::str::from_utf8(&data) {
            ensure!(
                control::redact(text) == text,
                "静态文件疑含敏感信息，拒绝发布"
            );
        }
        fs::write(stage.join(&name), &data)?;
        fs::set_permissions(stage.join(&name), fs::Permissions::from_mode(0o644))?;
        files.push((format!("{prefix}{name}"), hash(&data)));
    }
    Ok(())
}

impl Site {
    fn new(cfg: &Config) -> Result<Self> {
        let root = cfg.supervisor.publish.landing(cfg)?;
        let snapshot = tempfile::tempdir()?;
        let mut files = vec![];
        collect(&root, snapshot.path(), "", &mut files)?;
        files.sort();
        ensure!(
            files.iter().any(|(n, _)| n == "index.html"),
            "missing landing/index.html"
        );
        Ok(Self { snapshot, files })
    }
    fn scp_command(&self, cfg: &Settings) -> Result<Command> {
        let mut cmd = Command::new("/usr/bin/scp");
        cmd.env_clear()
            .arg("-P")
            .arg(cfg.ssh_port().to_string())
            .args([
                "-F",
                "/dev/null",
                "-B",
                "-r",
                "-o",
                "IdentitiesOnly=yes",
                "-o",
                "StrictHostKeyChecking=yes",
                "-o",
                "ConnectTimeout=15",
                "-i",
            ])
            .arg(&cfg.identity_file);
        for file in fs::read_dir(self.snapshot.path())? {
            cmd.arg(file?.path());
        }
        cmd.arg(cfg.target());
        Ok(cmd)
    }
    fn upload(&self, cfg: &Settings) -> Result<()> {
        let meta = fs::symlink_metadata(&cfg.identity_file)?;
        ensure!(
            meta.is_file() && meta.permissions().mode() & 0o077 == 0,
            "SSH key must be a private regular file"
        );
        let mut cmd = self.scp_command(cfg)?;
        let out = run(&mut cmd, "", 600)?;
        if out.code != 0 {
            if out.err.contains("Host key verification failed") {
                anyhow::bail!("请在本机独立核验并登记 SSH 主机指纹后重试");
            }
            anyhow::bail!("SCP 失败，请检查主机指纹、登录和目录权限，可能有部分文件已上传");
        }
        Ok(())
    }
}

fn git(repo: &Repo, args: &[&str], index: Option<&Path>) -> Result<String> {
    let mut cmd = clean("git", Path::new(&repo.path), repo);
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE");
    if let Some(path) = index {
        cmd.env("GIT_INDEX_FILE", path);
    }
    let out = run(cmd.args(args), "", 180)?;
    ensure!(
        out.code == 0,
        "{}: git {} 失败，请在本机检查仓库状态及认证",
        repo.repository,
        args[0]
    );
    Ok(out.text.trim_end_matches('\n').into())
}

#[derive(Serialize)]
struct Change {
    name: String,
    head: String,
    remote: String,
    url: String,
    tree: String,
    files: Vec<String>,
}

fn stage(repo: &Repo, files: &[String], index: Option<&Path>) -> Result<String> {
    for chunk in files.chunks(128) {
        let mut args = vec!["add", "-A", "--"];
        args.extend(chunk.iter().map(String::as_str));
        git(repo, &args, index)?;
    }
    git(repo, &["write-tree"], index)
}

// Log redaction deliberately treats even an empty assignment as sensitive.
// For Git, distinguish empty templates and shell references from literal values.
fn sensitive_addition(path: &str, line: &str) -> bool {
    use regex::Regex;
    use std::sync::LazyLock;
    static EMPTY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z_][A-Z_0-9]*=$").unwrap());
    static SHELL_REF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"\$\{[A-Z_][A-Z_0-9]*:-\}|^\s*export [A-Z_][A-Z_0-9]*="\$\{[A-Z_][A-Z_0-9]*(?:\[[0-9]+\])?\}"\s*$"#).unwrap()
    });
    static PEM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"-----(?:BEGIN|END) [^-]*PRIVATE KEY-{5}").unwrap());
    if PEM.is_match(line) {
        return true;
    }
    if control::redact(line) == line {
        return false;
    }
    if (path.ends_with(".env.example") || path.ends_with(".env")) && EMPTY.is_match(line) {
        return false;
    }
    if path.ends_with(".sh") {
        let remaining = SHELL_REF.replace_all(line, "");
        return control::redact(&remaining) != remaining;
    }
    true
}

fn check_patch(name: &str, patch: &str) -> Result<()> {
    let mut path = "";
    let mut next = None;
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            path = "";
            next = None;
        } else if line.starts_with("@@ ") {
            next = Some(
                line.split_whitespace()
                    .nth(2)
                    .and_then(|s| s.strip_prefix('+'))
                    .and_then(|s| s.split(',').next())
                    .and_then(|s| s.parse::<usize>().ok())
                    .context("invalid diff hunk")?,
            );
        } else if let Some(n) = next.as_mut() {
            if let Some(added) = line.strip_prefix('+') {
                ensure!(
                    !sensitive_addition(path, added),
                    "{name}: {}:{n} 变更疑含敏感信息，请先人工检查",
                    control::redact(path)
                );
                *n += 1;
            } else if line.starts_with(' ') {
                *n += 1;
            }
        } else if let Some(file) = line.strip_prefix("+++ ") {
            path = file.strip_prefix("b/").unwrap_or(file);
        }
    }
    Ok(())
}

fn preview_repo(repo: &Repo) -> Result<Option<Change>> {
    let get = |args: &[&str]| git(repo, args, None);
    let name = &repo.repository;
    ensure!(
        repo.base_branch == "main" && get(&["symbolic-ref", "--short", "HEAD"])? == "main",
        "{name}: 仅允许 main"
    );
    let url = origin_url(Path::new(&repo.path), repo)?;
    ensure!(
        get(&["remote", "get-url", "--push", "--all", "origin"])? == url,
        "{name}: push 目标与配置不符"
    );
    let head = get(&["rev-parse", "HEAD"])?;
    let remote = get(&["rev-parse", "refs/remotes/origin/main"])?;
    ensure!(
        get(&["rev-list", "--count", "HEAD..origin/main"])? == "0",
        "{name}: 落后或偏离 origin/main，需先手动同步"
    );
    let status = get(&["status", "--porcelain=v1", "--no-renames", "-z", "-uall"])?;
    let mut files = vec![];
    for row in status.split_terminator('\0') {
        let file = row.get(3..).context("invalid git status")?;
        let lower = file.to_ascii_lowercase();
        if lower
            .split('/')
            .any(|s| matches!(s, "__pycache__" | ".ds_store"))
            && row.starts_with("??")
        {
            continue;
        }
        ensure!(
            crate::config::relative(file)
                && !file.contains(char::is_control)
                && !lower
                    .split('/')
                    .any(|s| (s.starts_with(".env") && s != ".env.example")
                        || matches!(
                            s,
                            ".ssh"
                                | ".aws"
                                | "id_rsa"
                                | "id_ed25519"
                                | ".npmrc"
                                | ".netrc"
                                | ".gitmodules"
                        )
                        || s.ends_with(".pem")
                        || s.ends_with(".key")
                        || s.ends_with(".p12")),
            "{name}: 含敏感或不安全的文件路径 {:?}，请先人工检查",
            control::redact(file)
        );
        ensure!(
            row.starts_with("??") || row.starts_with(' '),
            "{name}: 已有暂存或冲突内容，请先人工处理"
        );
        let path = Path::new(&repo.path).join(file);
        if !row.starts_with(" D") {
            ensure!(path.symlink_metadata()?.is_file(), "{name}: 只支持普通文件");
        }
        files.push(file.to_owned());
    }
    if files.is_empty() && head == remote {
        return Ok(None);
    }
    // Freeze a Git tree without staging anything in the user's index.
    let temp = tempfile::tempdir()?;
    let index = temp.path().join("index");
    git(repo, &["read-tree", &head], Some(&index))?;
    let tree = stage(repo, &files, Some(&index))?;
    let patch = get(&[
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "-U0",
        &remote,
        &tree,
    ])?;
    check_patch(name, &patch)?;
    Ok(Some(Change {
        name: name.clone(),
        head,
        remote,
        url,
        tree,
        files,
    }))
}

fn push(repo: &Repo, c: &Change) -> Result<String> {
    let get = |args: &[&str]| git(repo, args, None);
    ensure!(
        get(&["ls-remote", "--exit-code", &c.url, "refs/heads/main"])?
            .split_whitespace()
            .next()
            == Some(c.remote.as_str()),
        "远端 main 已变化，请先同步"
    );
    ensure!(
        get(&["rev-parse", "HEAD"])? == c.head
            && get(&["symbolic-ref", "--short", "HEAD"])? == "main",
        "分支已变化"
    );
    if !c.files.is_empty() {
        ensure!(
            stage(repo, &c.files, None)? == c.tree,
            "暂存内容与预览不符，请检查"
        );
        get(&["commit", "-m", "chore: sync reviewed workspace changes"])?;
        ensure!(get(&["rev-parse", "HEAD^"])? == c.head, "提交历史已变化");
    }
    let commit = get(&["rev-parse", "HEAD"])?;
    ensure!(
        get(&["rev-parse", &format!("{commit}^{{tree}}")])? == c.tree,
        "提交内容与预览不符"
    );
    get(&[
        "push",
        "--no-follow-tags",
        &c.url,
        &format!("{commit}:refs/heads/main"),
    ])?;
    Ok(commit)
}

struct Plan {
    site: Option<Site>,
    changes: Vec<Change>,
    digest: String,
    description: String,
}

fn prepare(cfg: &Config, request: &str) -> Result<Plan> {
    let settings = &cfg.supervisor.publish;
    let args = request.split_whitespace().collect::<Vec<_>>();
    let (deploy, selector) = match args.as_slice() {
        ["/deploy"] => (true, None),
        ["/push", name] => (false, Some(*name)),
        ["/release", name] => (true, Some(*name)),
        _ => anyhow::bail!("Invalid release preview request"),
    };
    let mut lines = vec![];
    let site = if deploy {
        let site = Site::new(cfg)?;
        lines.push(format!(
            "SCP：{}/landing → {}（SSH 端口 {}），覆盖同名静态文件（{} 个），不删除其他文件。",
            settings.repository,
            settings.target(),
            settings.ssh_port(),
            site.files.len()
        ));
        Some(site)
    } else {
        None
    };
    let mut changes = vec![];
    if let Some(selector) = selector {
        ensure!(settings.github_main, "GitHub 发布未启用");
        let repos = cfg
            .repositories
            .iter()
            .filter(|r| {
                selector == "all"
                    || r.repository == selector
                    || r.repository.rsplit('/').next() == Some(selector)
            })
            .collect::<Vec<_>>();
        ensure!(
            !repos.is_empty() && (selector == "all" || repos.len() == 1),
            "请选择配置中的唯一仓库名或 all"
        );
        let mut errors = vec![];
        for repo in repos {
            match preview_repo(repo) {
                Err(e) => errors.push(e.to_string()),
                Ok(None) => (),
                Ok(Some(c)) => {
                    lines.push(format!(
                        "{} → main：{} 个文件（包含未跟踪文件），HEAD {}，基线 {}。",
                        c.name,
                        c.files.len(),
                        clip_id(&c.head),
                        clip_id(&c.remote)
                    ));
                    lines.extend(c.files.iter().map(|p| format!("  {p}")));
                    changes.push(c);
                }
            }
        }
        ensure!(errors.is_empty(), "{}", errors.join("\n"));
    }
    ensure!(site.is_some() || !changes.is_empty(), "没有待推送的变更");
    let digest = hash(serde_json::to_vec(&(
        settings,
        request,
        site.as_ref().map(|v| &v.files),
        &changes,
    ))?);
    Ok(Plan {
        site,
        changes,
        digest,
        description: lines.join("\n"),
    })
}

fn clip_id(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

fn execute(cfg: &Config, request: &str, digest: &str, report: &mut Vec<String>) -> Result<()> {
    let plan = prepare(cfg, request)?;
    ensure!(plan.digest == digest, "预览后内容或配置已变化，请重新预览");
    if let Some(site) = plan.site {
        site.upload(&cfg.supervisor.publish)?;
        report.push(format!("SCP 完成：{} 个文件", site.files.len()));
    }
    for c in plan.changes {
        let commit = push(cfg.repo(Some(&c.name))?, &c)
            .with_context(|| format!("{} 推送未完成，请检查本地暂存区、提交与远端状态", c.name))?;
        report.push(format!("{} main 已推送 {}", c.name, clip_id(&commit)));
    }
    Ok(())
}

fn claim(db: &Connection, bot: i64, owner: i64, code: &str) -> Result<(String, String)> {
    db.query_row(
        "UPDATE supervisor_publications SET status='running'
        WHERE code=? AND bot=? AND owner=? AND status='pending' AND expires>?
        RETURNING request,digest",
        params![code, bot, owner, Utc::now().timestamp()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .context("确认码错误、已使用或已过期")
}

fn handle(
    s: &Service,
    db: &Connection,
    bot: i64,
    owner: i64,
    text: &str,
    nonce: &str,
) -> Result<String> {
    let cfg = &s.cfg;
    ensure!(
        cfg.supervisor.publish.enabled && super::authorized(s, owner),
        "发布未授权"
    );
    if text.split_whitespace().next() == Some("/confirm") {
        let code = text.trim_start_matches("/confirm").trim();
        let (request, digest) = claim(db, bot, owner, code)?;
        let mut report = vec![];
        let mut run = || {
            let _leases = cfg
                .supervisor
                .native_codex
                .then(|| super::writes::Writes::publication(s, &request))
                .transpose()?;
            execute(cfg, &request, &digest, &mut report)
        };
        let status = match run() {
            Ok(()) => "done",
            Err(e) => {
                report.push(format!(
                    "已停止：{}。不会自动重试。",
                    control::redact(&e.to_string())
                ));
                "failed"
            }
        };
        let result = report.join("\n");
        db.execute(
            "UPDATE supervisor_publications SET status=?,result=? WHERE code=?",
            params![status, result, code],
        )?;
        return Ok(result);
    }
    // Replacing a preview revokes the previous one even if the new checks fail.
    db.execute("UPDATE supervisor_publications SET status='superseded' WHERE bot=? AND owner=? AND status='pending'",params![bot,owner])?;
    let plan = prepare(cfg, text)?;
    let code = format!("{:012x}", rand::random::<u64>() & 0xffffffffffff);
    let tx = db.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO supervisor_publications(code,bot,owner,request,digest,expires,status)
        VALUES(?,?,?,?,?,?,'pending')",
        params![
            code,
            bot,
            owner,
            text,
            plan.digest,
            Utc::now().timestamp() + 300
        ],
    )?;
    let description=format!("发布预览（尚未执行）\n{}\n\n快照 {} · 不自动回滚\n请核对以上内容，5 分钟内点击确认，过期自动撤回。",
        control::redact(&plan.description),clip_id(&plan.digest));
    ensure!(
        tx.execute(
            "INSERT OR REPLACE INTO supervisor_release_previews(nonce,code,description)
        SELECT nonce,?,? FROM supervisor_release_context WHERE nonce=?",
            params![code, description, nonce]
        )? == 1,
        "Inactive Master turn"
    );
    tx.commit()?;
    Ok("Telegram will display the verified preview and confirmation buttons automatically. Do not repeat the preview or ask for a code. If no other information is needed reply exactly PREVIEW_READY.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config(root: &Path) -> Config {
        let mut cfg = Config {
            repositories: vec![Repo {
                repository: "example/BI".into(),
                path: root.to_str().unwrap().into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        cfg.supervisor.direct_master = true;
        cfg.supervisor.publish = Settings {
            enabled: true,
            repository: "example/BI".into(),
            host: "site.example".into(),
            port: None,
            user: "operator".into(),
            destination: "/var/www/landing/".into(),
            identity_file: "/keys/site.pem".into(),
            github_main: true,
        };
        cfg
    }

    #[test]
    fn scp_port_is_validated_and_bound_to_the_preview() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        fs::create_dir(tmp.path().join("landing"))?;
        fs::write(tmp.path().join("landing/index.html"), "site")?;
        let mut cfg = config(tmp.path());
        let original = prepare(&cfg, "/deploy")?;
        assert_eq!(cfg.supervisor.publish.ssh_port(), 22);
        assert!(toml::from_str::<Settings>("port = 0").is_err());
        assert!(toml::from_str::<Settings>("port = 65536").is_err());
        cfg.supervisor.publish.port = toml::from_str::<Settings>("port = 23456")?.port;
        let preview = prepare(&cfg, "/deploy")?;
        assert_ne!(original.digest, preview.digest);
        assert!(preview.description.contains("SSH 端口 23456"));
        let cmd = preview.site.unwrap().scp_command(&cfg.supervisor.publish)?;
        let args: Vec<_> = cmd.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert!(args.windows(2).any(|pair| pair == ["-P", "23456"]));
        assert!(args.contains(&"StrictHostKeyChecking=yes"));
        assert_eq!(
            args.last(),
            Some(&"operator@site.example:/var/www/landing/")
        );
        Ok(())
    }

    #[test]
    fn one_shot_owner_bound_and_expiring() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        db.execute_batch("INSERT INTO supervisor_publications VALUES('ok',1,2,'/deploy','digest',9999999999,'pending',NULL),('old',1,2,'/deploy','digest',1,'pending',NULL)")?;
        assert!(claim(&db, 1, 3, "ok").is_err());
        assert!(claim(&db, 2, 2, "ok").is_err());
        assert!(claim(&db, 1, 2, "old").is_err());
        assert_eq!(claim(&db, 1, 2, "ok")?.0, "/deploy");
        assert!(claim(&db, 1, 2, "ok").is_err());
        Ok(())
    }

    #[test]
    #[ignore = "read-only landing preview using CTOLOOP_TEST_LANDING_REPO"]
    fn preview_local_site() -> Result<()> {
        let root = std::env::var("CTOLOOP_TEST_LANDING_REPO")?;
        let cfg = config(Path::new(&root));
        let plan = prepare(&cfg, "/deploy")?;
        println!(
            "{} static files, snapshot {}",
            plan.site.unwrap().files.len(),
            clip_id(&plan.digest)
        );
        Ok(())
    }

    #[test]
    fn static_snapshot_rejects_changes_and_symlinks() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cfg = config(tmp.path());
        let dir = tmp.path().join("landing");
        fs::create_dir(&dir)?;
        fs::write(dir.join("index.html"), "hello")?;
        fs::write(dir.join("a.pem"), "not public")?;
        fs::write(dir.join(".env"), "not public")?;
        let plan = prepare(&cfg, "/deploy")?;
        assert_eq!(plan.site.as_ref().unwrap().files.len(), 1);
        fs::write(dir.join("index.html"), "new")?;
        assert_ne!(plan.digest, prepare(&cfg, "/deploy")?.digest);
        std::os::unix::fs::symlink("index.html", dir.join("other.html"))?;
        assert!(prepare(&cfg, "/deploy").is_err());
        Ok(())
    }

    #[test]
    fn scanner_checks_values_even_in_examples_and_shell_scripts() {
        let key = crate::telegram::TOKEN_ENV;
        let template = format!("{key}=");
        let reference = format!("if [[ -z ${{{key}:-}} ]]; then");
        let export = format!("export {key}=\"${{BASH_REMATCH[3]}}\"");
        assert!(!sensitive_addition("examples/telegram.env", &template));
        assert!(!sensitive_addition("run.sh", &reference));
        assert!(!sensitive_addition("run.sh", &export));
        for path in ["examples/telegram.env", "run.sh", "tests/sample.rs"] {
            for line in [
                format!("{template}private-value"),
                format!("{reference} {template}private-value"),
                format!("{export} # {template}private-value"),
                format!("-----BEGIN {}-----", "OPENSSH PRIVATE KEY"),
                format!("{}{}", "ghp", "_sample"),
            ] {
                assert!(sensitive_addition(path, &line));
            }
        }
        let patch = format!("diff --git a/run.sh b/run.sh\n+++ b/run.sh\n@@ -1 +2 @@\n-old\n+{reference}\n@@ -4 +8,2 @@\n-old\n+++ b/decoy\n+{template}private-value");
        let error = check_patch("org/repo", &patch).unwrap_err().to_string();
        assert!(error.contains("run.sh:9"));
        assert!(!error.contains("private-value"));
    }

    #[test]
    #[ignore = "checks configured local Git trees; no confirmation, commit or push"]
    fn preview_configured_repositories() -> Result<()> {
        let path = std::env::var("CTOLOOP_TEST_RELEASE_CONFIG")?;
        let cfg = Config::load(Path::new(&path))?;
        ensure!(cfg.supervisor.publish.enabled, "publishing disabled");
        let preview = prepare(&cfg, "/push all")?;
        println!("Checked {} repositories", cfg.repositories.len());
        for change in preview.changes {
            println!("{}: {} files", change.name, change.files.len());
        }
        Ok(())
    }

    #[test]
    fn git_preview_binds_content_without_changing_index() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cfg = config(tmp.path());
        let repo = &cfg.repositories[0];
        let g = |args: &[&str]| git(repo, args, None);
        g(&["init"])?;
        g(&["symbolic-ref", "HEAD", "refs/heads/main"])?;
        g(&[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "--allow-empty",
            "-m",
            "base",
        ])?;
        g(&[
            "remote",
            "add",
            "origin",
            "https://github.com/example/BI.git",
        ])?;
        g(&["update-ref", "refs/remotes/origin/main", "HEAD"])?;
        fs::write(tmp.path().join("new.txt"), "one")?;
        let before = prepare(&cfg, "/push BI")?;
        assert_eq!(before.changes[0].files, ["new.txt"]);
        assert_eq!(g(&["diff", "--cached", "--name-only"])?, "");
        fs::write(tmp.path().join("new.txt"), "two")?;
        assert_ne!(before.digest, prepare(&cfg, "/push BI")?.digest);
        g(&[
            "remote",
            "set-url",
            "--push",
            "origin",
            "https://github.com/other/repo.git",
        ])?;
        assert!(prepare(&cfg, "/push BI").is_err());
        g(&[
            "remote",
            "set-url",
            "--push",
            "origin",
            "https://github.com/example/BI.git",
        ])?;
        fs::write(tmp.path().join("key.pem"), "not a real key")?;
        assert!(prepare(&cfg, "/push BI").is_err());
        Ok(())
    }
}
