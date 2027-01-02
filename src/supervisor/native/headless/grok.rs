//! Grok Build unified CLI v2. Use the message envelope (stream-json), not ACP
//! updates (streaming-json). Only the terminal result can supply an answer.
use super::*;

pub(in crate::supervisor) fn check(cfg: &Config) -> Result<()> {
    let mut cmd = command(cfg, cfg.repositories[0].cwd(), &cfg.grok.executable);
    let version =
        run_command(cmd.arg("--version"), "", 10).context("Grok Build CLI unavailable")?;
    ensure!(
        version.code == 0 && version.text.trim().starts_with("grok 2."),
        "Grok Build unified CLI 2.x required"
    );
    let mut cmd = command(cfg, cfg.repositories[0].cwd(), &cfg.grok.executable);
    let help = run_command(cmd.arg("--help"), "", 10)?;
    ensure!(
        help.code == 0
            && [
                "--single",
                "--session-id",
                "--resume",
                "--cwd",
                "--sandbox",
                "--permission-mode",
                "--verbatim",
                "--no-memory",
                "--disable-web-search",
                "--deny",
                "--allow",
                "stream-json"
            ]
            .iter()
            .all(|f| help.text.contains(f) || help.err.contains(f)),
        "incompatible Grok Build CLI flags"
    );
    Ok(())
}

fn fresh_session() -> String {
    let mut bytes = rand::random::<[u8; 16]>();
    bytes[6] = (bytes[6] & 15) | 0x40;
    bytes[8] = (bytes[8] & 63) | 0x80;
    let s = format!("{:032x}", u128::from_be_bytes(bytes));
    format!(
        "{}-{}-{}-{}-{}",
        &s[..8],
        &s[8..12],
        &s[12..16],
        &s[16..20],
        &s[20..]
    )
}

pub(super) fn prepare(
    cfg: &Config,
    route: &Route,
    cwd: &Path,
    write: bool,
    message: &str,
    prior: Option<&str>,
    plan: bool,
) -> (Command, String, Stream) {
    let mut cmd = command(cfg, cwd, &cfg.grok.executable);
    let id = prior.map(str::to_owned).unwrap_or_else(fresh_session);
    cmd.arg("--cwd").arg(cwd).args([
        "--no-memory",
        "--disable-web-search",
        "--verbatim",
        "--permission-mode",
        "dontAsk",
        "--sandbox",
        if write { "strict" } else { "read-only" },
        "--deny",
        "MCPTool",
        "--allow",
        "Read",
        "--allow",
        "Grep",
    ]);
    if write {
        cmd.args(["--allow", "Edit"]);
    } else {
        cmd.args(["--deny", "Edit", "--deny", "Bash"]);
    }
    if !route.session.model.is_empty() {
        cmd.arg("--model").arg(&route.session.model);
    }
    if !route.session.effort.is_empty() {
        cmd.arg("--effort").arg(&route.session.effort);
    }
    cmd.arg(if prior.is_some() {
        "--resume"
    } else {
        "--session-id"
    })
    .arg(&id);
    // Put -p last with no positional value. The prompt stays on stdin.
    cmd.args(["--output-format", "stream-json", "-p"]);
    let input = if plan {
        format!("Return only one JSON object, with no markdown. Required shape: {{\"answer\":\"\",\"projects\":[{{\"repository\":\"owner/repo\",\"objective\":\"task\"}}]}}. Use [] for conversation.\n{message}\n")
    } else {
        format!("{message}\n")
    };
    (
        cmd,
        input,
        Stream {
            id,
            plan,
            bound: false,
            result: None,
            completed: HashSet::new(),
        },
    )
}

pub(super) struct Stream {
    id: String,
    plan: bool,
    bound: bool,
    result: Option<Value>,
    completed: HashSet<String>,
}

impl Stream {
    pub(super) fn event(
        &mut self,
        e: &Value,
        agents: &mut SubAgents<'_>,
        who: permission::Recipient,
        mut observe: impl FnMut(Value),
    ) -> Result<()> {
        ensure!(self.result.is_none(), "data after Grok result");
        let kind = e["type"].as_str().context("missing Grok event type")?;
        if let Some(sid) = e["session_id"].as_str() {
            ensure!(sid == self.id, "wrong Grok session");
            if !self.bound {
                started(sid, agents, who)?;
                observe(json!({"type":"thread.started","thread_id":sid}));
                observe(json!({"type":"turn.started"}));
                self.bound = true;
            }
        }
        match kind {
            "system" | "user" | "assistant" | "thinking" | "retry" => (),
            "tool_call" if self.bound => {
                let done = e["subtype"] == "completed";
                if done {
                    if let Some(call) = e["call_id"].as_str() {
                        if !self.completed.insert(call.to_owned()) {
                            return Ok(());
                        }
                    }
                }
                let call = &e["tool_call"];
                // An invocation ID or a model-written summary is not a subagent session ID.
                let task = call
                    .get("taskToolCall")
                    .or_else(|| call.get("subagentToolCall"));
                if let Some(task) = task {
                    if let Some(id) = [
                        &task["sessionId"],
                        &task["result"]["success"]["sessionId"],
                        &task["result"]["success"]["agentId"],
                        &e["subagent_session_id"],
                    ]
                    .into_iter()
                    .filter_map(Value::as_str)
                    .find(|v| codex::valid_uuid(v) && *v != self.id)
                    {
                        agents.start(&self.id, id);
                        if done {
                            agents.set_active(id, false);
                        }
                    }
                }
                let ty = if task.is_some() {
                    "collab_tool_call"
                } else if call.get("shellToolCall").is_some() {
                    "command_execution"
                } else if call.get("editToolCall").is_some() {
                    "file_change"
                } else {
                    "dynamic_tool_call"
                };
                observe(
                    json!({"type":if done {"item.completed"}else{"item.started"},"item":{"type":ty}}),
                );
            }
            "result" => {
                ensure!(
                    e["session_id"] == self.id
                        && e["subtype"] == "success"
                        && e["is_error"] != true
                        && e["error"].is_null(),
                    "Grok result failed or unbound"
                );
                let answer = e["result"].as_str().context("missing Grok result")?;
                let mut result = json!({"response":answer,"usage":e["usage"]});
                if self.plan {
                    result["structured_output"] =
                        serde_json::from_str(answer).context("invalid Grok plan JSON")?;
                }
                self.result = Some(result);
            }
            _ => bail!("unsupported or unbound Grok event"),
        }
        Ok(())
    }
    pub(super) fn finish(self) -> Result<(String, Value)> {
        Ok((self.id, self.result.context("missing Grok result")?))
    }
}
