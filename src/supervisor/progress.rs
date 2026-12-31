//! Observe only the current CLI stdout. Never forward raw tool data or model text.
use rusqlite::{params, Connection};
use serde_json::Value;
use std::{fs::File, os::unix::fs::FileExt};

pub(super) struct Observer<'a> {
    db: &'a Connection,
    id: i64,
    offset: u64,
    partial: Vec<u8>,
    skipping: bool,
    operations: i64,
}

impl<'a> Observer<'a> {
    pub fn new(db: &'a Connection, id: i64) -> Self {
        Self {
            db,
            id,
            offset: 0,
            partial: Vec::new(),
            skipping: false,
            operations: 0,
        }
    }

    pub fn poll(&mut self, output: &File) {
        // The child shares this descriptor's cursor. A normal read/seek could
        // corrupt both the next write and the authoritative final transcript.
        let mut buf = [0; 32768];
        let Ok(n) = output.read_at(&mut buf, self.offset) else {
            return;
        };
        self.offset += n as u64;
        let mut latest = None;
        for part in buf[..n].split_inclusive(|b| *b == b'\n') {
            self.skipping |= self.partial.len() + part.len() > 128 * 1024;
            if !self.skipping {
                self.partial.extend_from_slice(part);
            }
            if part.ends_with(b"\n") {
                if !self.skipping {
                    if let Ok(event) = serde_json::from_slice::<Value>(&self.partial) {
                        if let Some((label, ended)) = stage(&event) {
                            self.operations += i64::from(ended);
                            latest = Some(if ended {
                                format!("最近操作：{label}")
                            } else {
                                label.to_owned()
                            });
                        }
                    }
                }
                self.partial.clear();
                self.skipping = false;
            }
        }
        if let Some(label) = latest {
            // Progress is best-effort and must not fail or replay a turn.
            if self.db.execute(
                "UPDATE supervisor_progress SET stage=?,operations=? WHERE id=? AND final_notice IS NULL",
                params![label, self.operations, self.id],
            ).is_err() {
                eprintln!("Codex progress update unavailable");
            }
        }
    }
}

fn stage(event: &Value) -> Option<(&'static str, bool)> {
    let ended = match event["type"].as_str()? {
        "turn.started" => return Some(("处理请求", false)),
        "item.started" => false,
        "item.completed" => true,
        _ => return None,
    };
    let item = &event["item"];
    let label = match item["type"].as_str()? {
        "command_execution" => {
            let cmd = item["command"].as_str().unwrap_or_default();
            let cmd = cmd
                .split_once(" -lc ")
                .map_or(cmd, |(_, body)| body)
                .trim_start_matches(['\'', '"']);
            let mut words = cmd.split_whitespace();
            match (words.next()?.rsplit('/').next()?, words.next()) {
                ("cargo" | "npm" | "pnpm", Some("test"))
                | ("node", Some("--test"))
                | ("pytest", _) => "运行测试",
                ("cargo", Some("build")) => "构建项目",
                ("cargo", Some("check" | "clippy" | "fmt")) => "检查代码",
                ("git", _) => "执行 Git 操作",
                ("rg" | "grep" | "ls" | "cat" | "sed" | "head" | "tail" | "find", _) => {
                    "查看项目文件"
                }
                _ => "执行本地命令",
            }
        }
        "file_change" => "修改文件",
        "web_search" => "检索资料",
        "mcp_tool_call" if item["tool"] == "operator_release" => "调用发布工具",
        "mcp_tool_call" | "dynamic_tool_call" | "custom_tool_call" => "调用工具",
        "collab_tool_call" => "协调子任务",
        _ => return None,
    };
    Some((label, ended))
}
