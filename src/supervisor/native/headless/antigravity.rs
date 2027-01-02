//! Google Antigravity CLI headless NDJSON. No prompt, model output or credentials in argv.
use super::*;

const FLAGS: &[&str] = &[
    "--no-server",
    "--input-format",
    "--output-format",
    "--conversation",
    "--json-schema",
    "--settings",
    "--sandbox",
    "--disable-slash-commands",
];

pub(in crate::supervisor) fn check(cfg: &Config) -> Result<()> {
    let mut cmd = command(cfg, cfg.repositories[0].cwd(), &cfg.antigravity.executable);
    let out = run_command(cmd.arg("--help"), "", 10).context("Antigravity CLI unavailable")?;
    ensure!(
        out.code == 0
            && FLAGS
                .iter()
                .all(|flag| out.text.contains(flag) || out.err.contains(flag)),
        "Antigravity CLI lacks required headless flags; check agy --help"
    );
    eprintln!("Antigravity CLI flags checked. Login is verified by agy on the first task.");
    Ok(())
}

fn settings(write: bool) -> Value {
    let mut deny = vec!["mcp(*)", "read_url(*)", "execute_url(*)", "download_url(*)"];
    if !write {
        deny.extend(["write_file(*)", "command(*)"]);
    }
    json!({
        "agentMode": if write {"accept-edits"} else {"plan"},
        "toolPermission": if write {"proceed-in-sandbox"} else {"request-review"},
        "enableTerminalSandbox":true, "allowNonWorkspaceAccess":false,
        "permissions":{"deny":deny}
    })
}

fn schema(limit: usize) -> Value {
    json!({"type":"object","additionalProperties":false,"required":["answer","projects"],
        "properties":{
            "answer":{"type":"string"},
            "projects":{"type":"array","maxItems":limit,"items":{
                "type":"object","additionalProperties":false,"required":["repository","objective"],
                "properties":{"repository":{"type":"string"},"objective":{"type":"string"}}
            }}
        }
    })
}

// A single invocation gets exactly one user message and must finish exactly one
// conversation. Never inspect free-form model text for lifecycle events.
#[derive(Default)]
pub(super) struct Stream {
    thread: Option<String>,
    result: Option<Value>,
    completed: HashSet<u64>,
}

impl Stream {
    pub(super) fn event(
        &mut self,
        event: &Value,
        expected: Option<&str>,
        cwd: &Path,
        agents: &mut SubAgents<'_>,
        who: permission::Recipient,
        mut observe: impl FnMut(Value),
    ) -> Result<()> {
        ensure!(
            self.result.is_none(),
            "unexpected data after Antigravity result"
        );
        match event["event"].as_str() {
            Some("init") => {
                let id = event["conversation_id"]
                    .as_str()
                    .context("missing Antigravity conversation ID")?;
                ensure!(
                    self.thread.is_none()
                        && codex::valid_uuid(id)
                        && expected.is_none_or(|v| v == id),
                    "incorrect Antigravity conversation binding"
                );
                let init = &event["init"];
                ensure!(
                    init["cwd"].as_str().is_some_and(|s| Path::new(s) == cwd)
                        && matches!(
                            init["permission_mode"].as_str(),
                            Some("request-review" | "proceed-in-sandbox" | "strict")
                        ),
                    "unexpected Antigravity workspace or permissions"
                );
                self.thread = Some(id.to_owned());
                started(id, agents, who)?;
                observe(json!({"type":"thread.started","thread_id":id}));
                observe(json!({"type":"turn.started"}));
            }
            Some("step_update") => {
                let parent = self.thread.as_deref().context("missing Antigravity init")?;
                let step = &event["step_update"];
                let id = step["conversation_id"]
                    .as_str()
                    .context("missing step conversation")?;
                if id != parent {
                    // Nested agent steps must never supply the parent result or create sibling IDs.
                    if step["step_type"] == "checkpoint" && step["state"] == "DONE" {
                        agents.set_active(id, false);
                    } else if step["state"] == "ACTIVE" {
                        agents.set_active(id, true);
                    }
                    return Ok(());
                }
                if let Some(children) = step["subagent_info"]["subagents"].as_array() {
                    for child in children {
                        if let Some(id) = child["conversation_id"].as_str() {
                            agents.start(parent, id);
                        }
                    }
                }
                let typ = if !step["subagent_info"].is_null() {
                    "collab_tool_call"
                } else if step["step_type"] == "tool" {
                    match step["tool_name"].as_str() {
                        Some("run_command") => "command_execution",
                        Some(
                            "write_to_file" | "replace_file_content" | "multi_replace_file_content",
                        ) => "file_change",
                        _ => "dynamic_tool_call",
                    }
                } else {
                    return Ok(());
                };
                let index = step["step_index"]
                    .as_u64()
                    .context("missing Antigravity step index")?;
                let done = step["state"] == "DONE";
                if done && !self.completed.insert(index) {
                    return Ok(());
                }
                observe(
                    json!({"type":if done {"item.completed"} else {"item.started"},
                    "item":{"id":index.to_string(),"type":typ}}),
                );
            }
            Some("result") => {
                let id = self
                    .thread
                    .as_deref()
                    .context("Antigravity did not initialize; check login and CLI settings")?;
                let result = &event["result"];
                ensure!(
                    result["conversation_id"] == id
                        && result["status"] == "SUCCESS"
                        && result["error"].as_str().is_none_or(str::is_empty),
                    "Antigravity task failed or returned a different conversation"
                );
                self.result = Some(result.clone());
            }
            _ => bail!("invalid Antigravity stream event"),
        }
        Ok(())
    }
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
    let mut cmd = command(cfg, cwd, &cfg.antigravity.executable);
    cmd.args([
        "--no-server",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--disable-slash-commands",
        "--sandbox",
        "--settings",
    ])
    .arg(settings(write).to_string());
    if !route.session.model.is_empty() {
        cmd.arg("--model").arg(&route.session.model);
    }
    if !route.session.effort.is_empty() {
        cmd.arg("--effort").arg(&route.session.effort);
    }
    if let Some(id) = prior {
        cmd.arg("--conversation").arg(id);
    }
    if plan {
        cmd.arg("--json-schema")
            .arg(schema(cfg.supervisor.max_projects).to_string());
    }
    let stdin = format!(
        "{}\n",
        json!({"event":"user","message":{"content":message}})
    );

    (cmd, stdin, Stream::default())
}
impl Stream {
    pub(super) fn finish(self) -> Result<(String, Value)> {
        let stream = self;
        let thread = stream.thread.context("missing Antigravity init")?;
        let result = stream.result.context("missing Antigravity result")?;

        Ok((thread, result))
    }
}
