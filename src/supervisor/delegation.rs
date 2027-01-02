//! A per-turn MCP bridge, also available when resuming an existing Main thread.
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{
    fs::{self, File, Permissions},
    io::{BufRead, BufReader, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

const TOOL: &str = "run_projects";

fn tool_definition() -> Value {
    json!({
        "name":TOOL,
        "description":"Open one Codex CLI session per configured repository. Submit independent projects together for parallel execution. Each project session owns its native sub-agents and returns a single handoff.",
        "inputSchema":{"type":"object","additionalProperties":false,"required":["projects"],"properties":{
            "projects":{"type":"array","minItems":1,"items":{
                "type":"object","additionalProperties":false,"required":["repository","objective"],
                "properties":{"repository":{"type":"string"},"objective":{"type":"string"}}
            }}
        }}
    })
}

pub(super) struct Broker {
    directory: tempfile::TempDir,
}

impl Broker {
    pub fn new() -> Result<Self> {
        let directory = tempfile::Builder::new()
            .prefix("ctoloop-delegation-")
            .permissions(Permissions::from_mode(0o700))
            .tempdir()?;
        Ok(Self { directory })
    }

    pub fn configure(&self, cmd: &mut Command) -> Result<()> {
        let config = self.config()?;
        for key in ["command", "args", "tool_timeout_sec", "enabled_tools"] {
            let value = &config[key];
            cmd.args([
                "-c",
                &format!("mcp_servers.ctoloop_delegation.{key}={value}"),
            ]);
        }
        cmd.args([
            "-c",
            &format!(
                "mcp_servers.ctoloop_delegation.tools.{}.approval_mode=\"approve\"",
                TOOL
            ),
        ]);
        Ok(())
    }

    fn config(&self) -> Result<Value> {
        Ok(json!({
            "command": std::env::current_exe()?,
            "args": ["native-delegation-tool", self.directory.path(), TOOL],
            "tool_timeout_sec": 86400,
            "enabled_tools": [TOOL],
            "tools": {(TOOL): {"approval_mode":"approve"}},
        }))
    }

    pub fn accept(&self) -> Result<Option<(PathBuf, Value)>> {
        for entry in fs::read_dir(self.directory.path())? {
            let entry = entry?;
            if !entry.file_name().to_string_lossy().starts_with("call-")
                || !entry.file_type()?.is_dir()
            {
                continue;
            }
            let request = entry.path().join("request");
            let args = read_file(&request)?;
            if let Some(args) = args {
                fs::remove_file(request)?;
                return Ok(Some((entry.path(), args)));
            }
        }
        Ok(None)
    }
}

fn read(input: &mut impl BufRead) -> Result<Option<Value>> {
    let mut bytes = Vec::new();
    if input.take(256 * 1024).read_until(b'\n', &mut bytes)? == 0 {
        return Ok(None);
    }
    ensure!(
        bytes.ends_with(b"\n"),
        "incomplete or oversized delegation message"
    );
    Ok(Some(serde_json::from_slice(&bytes)?))
}

fn read_file(path: &Path) -> Result<Option<Value>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => ensure!(meta.is_file(), "invalid delegation message file"),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    }
    read(&mut BufReader::new(File::open(path)?))
}

fn write_file(directory: &Path, name: &str, value: &Value) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    writeln!(file, "{value}")?;
    file.persist_noclobber(directory.join(name))?;
    Ok(())
}

pub(super) fn respond(peer: &Path, response: Result<Value>) -> Result<()> {
    let (error, text) = match response {
        Ok(value) => (false, value.to_string()),
        Err(err) => (true, err.to_string()),
    };
    let content = json!({"isError":error,"content":[{"type":"text","text":text}]});
    write_file(peer, "response", &content)
}

fn call(directory: &Path, arguments: &Value) -> Result<Value> {
    let request = tempfile::Builder::new()
        .prefix("call-")
        .tempdir_in(directory)?;
    write_file(request.path(), "request", arguments)?;
    let response = request.path().join("response");
    let deadline = Instant::now() + Duration::from_secs(86400);
    while directory.is_dir() && Instant::now() < deadline {
        if let Some(result) = read_file(&response)? {
            return Ok(result);
        }
        thread::sleep(Duration::from_millis(50));
    }
    anyhow::bail!("delegation session closed")
}

pub fn serve(directory: &Path, tool: &str) -> Result<()> {
    ensure!(tool == TOOL, "unknown delegation tool");
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    while let Some(req) = read(&mut input)? {
        let Some(id) = req.get("id") else { continue };
        let result = match req["method"].as_str() {
            Some("initialize") => json!({"protocolVersion":req["params"]["protocolVersion"],
                "capabilities":{"tools":{}},"serverInfo":{"name":"ctoloop-delegation","version":env!("CARGO_PKG_VERSION")}}),
            Some("ping") => json!({}),
            Some("tools/list") => json!({"tools":[tool_definition()]}),
            Some("tools/call") if req["params"]["name"] == TOOL =>
                call(directory, &req["params"]["arguments"]).unwrap_or_else(|_| {
                    json!({"isError":true,"content":[{"type":"text","text":"Delegation session unavailable"}]})
                }),
            _ => {
                writeln!(output, "{}", json!({"jsonrpc":"2.0","id":id,
                    "error":{"code":-32601,"message":"Unknown delegation method"}}))?;
                output.flush()?;
                continue;
            }
        };
        writeln!(
            output,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"result":result})
        )?;
        output.flush()?;
    }
    Ok(())
}
