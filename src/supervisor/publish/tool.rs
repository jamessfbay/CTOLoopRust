//! A narrow stdio tool for Codex, never a Telegram message handler.
use super::*;

pub(crate) struct Tool {
    config: PathBuf,
    nonce: String,
}

impl Tool {
    pub(crate) fn bind(db: &Connection, config: &Path, message: &str) -> Result<Self> {
        let nonce = format!("{:032x}", rand::random::<u128>());
        db.execute(
            "INSERT INTO supervisor_release_context VALUES(1,?,?)",
            params![nonce, hash(message.trim())],
        )?;
        Ok(Self {
            config: config.into(),
            nonce,
        })
    }

    pub(crate) fn configure(&self, cmd: &mut Command) -> Result<()> {
        let cwd = self.config.parent().context("missing runtime directory")?;
        let args = json!(["--config", self.config, "master-release-tool", self.nonce]);
        for (key, value) in [
            ("command", json!(std::env::current_exe()?)),
            ("args", args),
            ("cwd", json!(cwd)),
            ("tool_timeout_sec", json!(900)),
            // The headless CLI cannot answer interactive prompts. Only this tool
            // may run without one; invoke() still requires a separate signed-in
            // operator turn matching the one-time code before any external write.
            ("enabled_tools", json!(["operator_release"])),
            ("tools.operator_release.approval_mode", json!("approve")),
        ] {
            cmd.args(["-c", &format!("mcp_servers.release.{key}={value}")]);
        }
        Ok(())
    }
}

fn invoke(s: &Service, nonce: &str, args: &Value) -> Result<String> {
    let db = s.db.conn()?;
    let (bot, owner, input): (i64, i64, String) = db
        .query_row(
            "SELECT bot,owner,message_hash FROM supervisor_active_turn
         JOIN supervisor_release_context USING(singleton) WHERE nonce=?",
            [nonce],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .context("Inactive Master turn")?;
    let request = match args["operation"].as_str() {
        Some("preview_site") => "/deploy".to_owned(),
        Some("preview_all_and_site") => "/release all".to_owned(),
        Some("preview_push") => {
            let repo = args["repository"]
                .as_str()
                .context("Repository or all required")?;
            ensure!(
                !repo.is_empty() && !repo.contains(char::is_whitespace),
                "Invalid repository"
            );
            format!("/push {repo}")
        }
        Some("confirm") => {
            let code = args["code"].as_str().context("Missing confirmation code")?;
            ensure!(
                code.len() == 12 && code.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid confirmation code"
            );
            // Only the authenticated input of this turn can grant authority.
            // A tool invocation, past message or model-generated reply cannot.
            ensure!(
                input == hash(format!("/confirm {code}"))
                    || input == hash(format!("确认发布 {code}")),
                "The operator must send the exact confirmation in a separate message"
            );
            format!("/confirm {code}")
        }
        _ => anyhow::bail!("Unknown release operation"),
    };
    handle(s, &db, bot, owner, &request, nonce)
}

fn response(s: &Service, nonce: &str, req: &Value) -> Value {
    let id = &req["id"];
    let result = match req["method"].as_str() {
        Some("initialize") => json!({
            "protocolVersion":req["params"]["protocolVersion"],
            "capabilities":{"tools":{}},
            "serverInfo":{"name":"ctoloop-release","version":env!("CARGO_PKG_VERSION")}
        }),
        Some("ping") => json!({}),
        Some("tools/list") => json!({"tools":[{
            "name":"operator_release",
            "description":"Preview a requested site upload, GitHub main push or both. Telegram renders the preview with buttons. For a separate /confirm CODE message call confirm with exactly that code, never generate another preview.",
            "inputSchema":{"type":"object","additionalProperties":false,"required":["operation"],"properties":{
                "operation":{"type":"string","enum":["preview_site","preview_push","preview_all_and_site","confirm"]},
                "repository":{"type":"string","description":"Configured repository name or all for preview_push"},
                "code":{"type":"string","description":"Exact operator confirmation code for confirm"}
            }}
        }]}),
        Some("tools/call") if req["params"]["name"] == "operator_release" => {
            let (error, text) = match invoke(s, nonce, &req["params"]["arguments"]) {
                Ok(text) => (text.contains("已停止："), text),
                Err(e) => (true, e.to_string()),
            };
            json!({"isError":error,"content":[{"type":"text","text":control::redact(&text)}]})
        }
        _ => {
            return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}})
        }
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

pub fn serve_tool(s: &Service, nonce: &str) -> Result<()> {
    ensure!(
        s.cfg.supervisor.enabled
            && s.cfg.supervisor.direct_master
            && s.cfg.supervisor.publish.enabled,
        "Release tool disabled"
    );
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?)?;
        if request.get("id").is_some() {
            writeln!(out, "{}", response(s, nonce, &request))?;
            out.flush()?;
        }
    }
    Ok(())
}

#[test]
fn headless_approval_is_limited_to_the_guarded_release_tool() -> Result<()> {
    let tool = Tool {
        config: PathBuf::from("/runtime/config.toml"),
        nonce: "test".into(),
    };
    let mut cmd = Command::new("codex");
    tool.configure(&mut cmd)?;
    let args: Vec<_> = cmd.get_args().map(|v| v.to_string_lossy()).collect();
    assert!(args
        .iter()
        .any(|v| v == r#"mcp_servers.release.enabled_tools=["operator_release"]"#));
    let approvals: Vec<_> = args
        .iter()
        .filter(|v| v.contains("approval"))
        .map(|v| v.as_ref())
        .collect();
    assert_eq!(
        approvals,
        [r#"mcp_servers.release.tools.operator_release.approval_mode="approve""#]
    );
    Ok(())
}

#[test]
fn release_requires_current_operator_confirmation_and_unchanged_snapshot() -> Result<()> {
    let root = tempfile::tempdir()?;
    let repo = root.path().join("repo");
    fs::create_dir_all(repo.join("landing"))?;
    let page = repo.join("landing/index.html");
    fs::write(&page, "v1")?;
    let path = root.path().join("config.toml");
    fs::write(
        &path,
        format!(
            r#"
[supervisor]
enabled = true
direct_master = true
[telegram]
allowed_user_ids = [111]
allow_issue_writes = true
[[repositories]]
repository = "org/repo"
path = "{}"
worktree_root = "work"
[[repositories.validation]]
name = "check"
argv = ["true"]
"#,
            repo.display()
        ),
    )?;
    let mut s = Service::new(&path)?;
    s.cfg.supervisor.publish = Settings {
        enabled: true,
        repository: "org/repo".into(),
        user: "operator".into(),
        host: "site.example".into(),
        port: None,
        destination: "/landing/".into(),
        identity_file: root.path().join("unused.pem"),
        github_main: false,
    };
    crate::supervisor::init(&s)?;
    let db = s.db.conn()?;
    db.execute("INSERT INTO supervisor_active_turn VALUES(1,901,111)", [])?;
    let first = Tool::bind(&db, &path, "发布官网")?;
    let preview = json!({"operation":"preview_site"});
    assert!(invoke(&s, "wrong", &preview).is_err());
    let receipt = invoke(&s, &first.nonce, &preview)?;
    let code: String = db.query_row(
        "SELECT code FROM supervisor_publications WHERE status='pending'",
        [],
        |r| r.get(0),
    )?;
    assert!(receipt.contains("PREVIEW_READY") && !receipt.contains(&code));
    let confirm = json!({"operation":"confirm","code":code});
    assert!(invoke(&s, &first.nonce, &confirm).is_err());
    db.execute("DELETE FROM supervisor_release_context", [])?;
    let next = Tool::bind(&db, &path, &format!("确认发布 {code}"))?;
    assert!(invoke(&s, &first.nonce, &confirm).is_err());
    fs::write(page, "v2")?;
    assert!(invoke(&s, &next.nonce, &confirm)?.contains("已变化"));
    assert!(invoke(&s, &next.nonce, &confirm).is_err());
    Ok(())
}
