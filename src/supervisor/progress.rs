//! Observe only the current CLI stdout. Only explicitly public commentary is eligible.
use regex::Regex;
use rusqlite::{params, Connection};
use serde_json::Value;
use std::{fs::File, os::unix::fs::FileExt, sync::LazyLock};

pub(super) fn commentary(event: &Value) -> Option<String> {
    let item = &event["item"];
    if event["type"] != "item.completed"
        || item["type"] != "agent_message"
        || item["phase"] != "commentary"
    {
        return None;
    }
    let text = item["text"].as_str()?.trim();
    if text.is_empty() || text.contains("```") || text.starts_with(['{', '[']) {
        return None;
    }
    // Drop sensitive updates as a whole, before clipping. Never preview arbitrary URLs.
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\[REDACTED\]|\d{6,}:[a-z0-9_-]{25,}|-----BEGIN [^-]*PRIVATE KEY|\b(?:https?|file)://|/(?:Users|home|private|tmp|var)/"
    ).unwrap()
    });
    let clean = super::control::redact(text);
    if PRIVATE.is_match(&clean) {
        return None;
    }
    let snippet = brief_update(&clean);
    (!snippet.is_empty()).then_some(snippet)
}

fn brief_update(text: &str) -> String {
    const LIMIT: usize = 60;
    let mut line = String::new();
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = compact
        .chars()
        .filter(|c| !c.is_control())
        .enumerate()
        .peekable();
    while let Some((index, c)) = chars.next() {
        if index == LIMIT {
            line.pop();
            if let Some((prefix, _)) = line.rsplit_once([' ', '，', '；', ',', ';']) {
                if prefix.chars().count() >= LIMIT / 2 {
                    return format!("{}…", prefix.trim_end());
                }
            }
            return format!("{}…", line.trim_end());
        }
        line.push(c);
        if matches!(c, '。' | '！' | '？' | '!' | '?')
            || (c == '.' && matches!(chars.peek(), Some((_, ' '))))
        {
            break;
        }
    }
    line
}

pub(super) fn save_commentary(db: &Connection, id: i64, body: &str) {
    if db
        .execute(
            "INSERT INTO supervisor_commentary(progress_id,body)
         SELECT id,? FROM supervisor_progress WHERE id=? AND final_notice IS NULL
         ON CONFLICT(progress_id) DO UPDATE SET body=excluded.body WHERE body!=excluded.body",
            params![body, id],
        )
        .is_err()
    {
        eprintln!("Codex commentary update unavailable");
    }
}

pub(super) struct Observer<'a> {
    db: &'a Connection,
    id: i64,
    lines: JsonLines,
    operations: i64,
}

pub(super) enum StartedAgent<'a> {
    Advisor,
    Project(&'a str),
    Worker(&'a str),
}

pub(super) fn record_agent_start(
    db: &Connection,
    progress_id: i64,
    thread: &str,
    agent: StartedAgent<'_>,
    provider: crate::config::Provider,
) {
    let (role, repository) = match agent {
        StartedAgent::Advisor => ("advisor", None),
        StartedAgent::Project(repo) => ("project", Some(repo)),
        StartedAgent::Worker(repo) => ("worker", Some(repo)),
    };
    if db
        .execute(
            "INSERT OR IGNORE INTO supervisor_started_agents(progress_id,thread,role,repository,active,provider)
             SELECT id,?1,?2,?3,1,?5 FROM supervisor_progress WHERE id=?4 AND final_notice IS NULL",
            params![thread, role, repository, progress_id, provider.key()],
        )
        .is_err()
    {
        eprintln!("Codex agent count update unavailable");
    }
}

pub(super) fn set_agent_active(db: &Connection, progress: i64, thread: &str, active: bool) {
    if db.execute(
        "UPDATE supervisor_started_agents SET active=?1 WHERE progress_id=?2 AND thread=?3 AND active!=?1",
        params![active, progress, thread],
    ).is_err() {
        eprintln!("Codex agent status update unavailable");
    }
}

impl<'a> Observer<'a> {
    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn observe(&mut self, event: &Value) {
        if let Some(text) = commentary(event) {
            save_commentary(self.db, self.id, &text);
        }
        if let Some((label, ended)) = stage(event) {
            self.operations += i64::from(ended);
            let _ = self.db.execute(
                "UPDATE supervisor_progress SET stage=?,operations=? WHERE id=? AND final_notice IS NULL",
                params![label,self.operations,self.id]);
        }
    }

    pub fn new(db: &'a Connection, id: i64) -> Self {
        Self {
            db,
            id,
            lines: JsonLines::default(),
            operations: 0,
        }
    }

    pub fn poll(&mut self, output: &File, done: bool) {
        let mut latest = None;
        let mut update = None;
        self.lines.poll(output, done, |event| {
            if let Some(body) = event.and_then(commentary) {
                update = Some(body);
            }
            if let Some((label, ended)) = event.and_then(stage) {
                self.operations += i64::from(ended);
                latest = Some(if ended {
                    format!("最近操作：{label}")
                } else {
                    label.to_owned()
                });
            }
        });
        if let Some(body) = update {
            save_commentary(self.db, self.id, &body);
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

#[derive(Default)]
pub(super) struct JsonLines {
    offset: u64,
    partial: Vec<u8>,
    skipping: bool,
}

impl JsonLines {
    // Use positional reads: the child shares the descriptor's write cursor.
    pub fn poll(&mut self, output: &File, done: bool, mut emit: impl FnMut(Option<&Value>)) {
        let mut buf = [0; 32768];
        let end = output
            .metadata()
            .map_or(0, |m| m.len())
            .min(32 * 1024 * 1024);
        while self.offset < end {
            let size = buf.len().min((end - self.offset) as usize);
            let Ok(n) = output.read_at(&mut buf[..size], self.offset) else {
                break;
            };
            if n == 0 {
                break;
            }
            self.offset += n as u64;
            for part in buf[..n].split_inclusive(|b| *b == b'\n') {
                self.skipping |= self.partial.len() + part.len() > 128 * 1024;
                if !self.skipping {
                    self.partial.extend_from_slice(part);
                }
                if part.ends_with(b"\n") {
                    self.flush(&mut emit);
                }
            }
        }
        if done && (self.skipping || !self.partial.is_empty()) {
            self.flush(&mut emit);
        }
    }

    fn flush(&mut self, emit: &mut impl FnMut(Option<&Value>)) {
        if self.skipping {
            emit(None);
        } else if !self.partial.iter().all(u8::is_ascii_whitespace) {
            emit(serde_json::from_slice(&self.partial).ok().as_ref());
        }
        self.partial.clear();
        self.skipping = false;
    }
}

// Best-effort classification only. Never copy an untrusted executable, argument
// or path into the journal or the Telegram progress message.
fn command_stage(command: &str) -> &'static str {
    let mut cmd = command.trim();
    for flag in [" -lc ", " -c "] {
        if let Some((shell, body)) = cmd.split_once(flag) {
            if matches!(
                shell.rsplit('/').next(),
                Some("bash" | "zsh" | "sh" | "fish")
            ) {
                cmd = body.trim_matches(['\'', '"']).trim();
                break;
            }
        }
    }
    if cmd.starts_with("cd ") {
        if let Some((_, body)) = cmd.split_once("&&") {
            cmd = body.trim();
        }
    }
    let mut words = cmd.split_whitespace().map(|s| s.trim_matches(['\'', '"']));
    let executable = words
        .find(|s| !s.contains('=') && !matches!(*s, "env" | "/usr/bin/env" | "exec" | "command"))
        .unwrap_or_default();
    let bin = executable.rsplit('/').next().unwrap_or_default();
    let args: Vec<_> = words.take(12).collect();
    let first = args.first().copied().unwrap_or_default();
    match bin {
        "python" | "python3" | "python3.11" | "python3.12" | "python3.13" | "python3.14" => {
            let target = args
                .iter()
                .find(|arg| !arg.starts_with('-'))
                .copied()
                .unwrap_or_default();
            match target.rsplit('/').next().unwrap_or_default() {
                "pytest" | "unittest" => "运行 Python 测试",
                "scripts.dataset_manifest" | "dataset_manifest.py" => "解析数据源清单",
                "scripts.dataset_schedule" | "dataset_schedule.py" => "检查采集计划",
                "scripts.dataset_collect" | "dataset_collect.py" => "运行数据采集器",
                "scripts.dataset_clean" | "dataset_clean.py" => "清洗数据",
                "scripts.dataset_report" | "dataset_report.py" => "生成数据报告",
                "scripts.dataset_verify" | "dataset_verify.py" => "核验数据一致性",
                "compileall" | "py_compile" => "检查 Python 语法",
                _ => "执行 Python 脚本",
            }
        }
        "pytest" | "pytest-3" => "运行 Python 测试",
        "node" if args.contains(&"--test") => "运行 Node 测试",
        "node" => "执行 Node 脚本",
        "cargo" | "npm" | "pnpm" => match first {
            "test" => "运行测试",
            "build" => "构建项目",
            "check" | "clippy" | "fmt" => "检查代码",
            _ => "执行项目工具",
        },
        "git" => match if first == "-C" {
            args.get(2).copied().unwrap_or_default()
        } else {
            first
        } {
            "diff" => "检查 Git 差异",
            "status" => "查看工作树状态",
            "show" | "log" => "查看 Git 历史",
            "ls-files" => "查看 Git 文件清单",
            _ => "执行 Git 操作",
        },
        "rg" | "grep" | "git-grep" => "搜索项目内容",
        "ls" | "find" | "tree" => "查找文件",
        "cat" | "sed" | "head" | "tail" | "nl" | "less" => "查看项目文件",
        "wc" | "du" | "stat" | "file" => "统计文件信息",
        "jq" => "检查 JSON 数据",
        "sqlite3" => "执行 SQLite 命令",
        "curl" | "wget" => "请求网络资源",
        "sha256sum" | "shasum" | "cmp" | "diff" => "比对文件",
        "pwd" | "which" | "uname" | "date" => "检查运行环境",
        "bash" | "sh" | "zsh" => "执行 Shell 脚本",
        _ => "执行本地命令",
    }
}

pub(super) fn stage(event: &Value) -> Option<(&'static str, bool)> {
    let ended = match event["type"].as_str()? {
        "turn.started" => return Some(("处理请求", false)),
        "item.started" => false,
        "item.completed" | "item.failed" => true,
        _ => return None,
    };
    let item = &event["item"];
    let label = match item["type"].as_str()? {
        "command_execution" => command_stage(item["command"].as_str().unwrap_or_default()),
        "file_change" => "修改文件",
        "checkout_lease" if ended => "结束等待仓库写入",
        "checkout_lease" => "等待同一仓库的写入权限",
        "web_search" => "检索资料",
        "mcp_tool_call" if item["tool"] == "operator_release" => "调用发布工具",
        "mcp_tool_call" | "dynamic_tool_call" | "custom_tool_call" => "调用工具",
        "collab_tool_call" => "协调子任务",
        _ => return None,
    };
    Some((label, ended))
}

#[cfg(test)]
mod tests {
    use super::{command_stage, commentary};
    use serde_json::json;

    #[test]
    fn short_progress_preserves_numbers_and_stops_before_next_steps() {
        let brief = super::brief_update;
        assert_eq!(
            brief("四个适配器已跑通合成样例，生成了 5 条观察和对应标签。我会继续测试。"),
            "四个适配器已跑通合成样例，生成了 5 条观察和对应标签。"
        );
        assert_eq!(
            brief("Python 3.11 passed. Next: CI."),
            "Python 3.11 passed."
        );
        assert_eq!(brief(&"验".repeat(60)), "验".repeat(60));
        let prefix = "Checked all 5 adapters against the fixture";
        assert_eq!(
            brief(&format!("{prefix} {}", "x".repeat(30))),
            format!("{prefix}…")
        );
    }

    #[test]
    fn only_public_cli_commentary_is_displayed() {
        let event = json!({"type":"item.completed","item":{
            "type":"agent_message","phase":"commentary","text":"  适配器通过。\n继续核验。 "}});
        assert_eq!(commentary(&event).as_deref(), Some("适配器通过。"));
        for phase in ["final_answer", "analysis", "", "unknown"] {
            let mut other = event.clone();
            other["item"]["phase"] = json!(phase);
            assert!(commentary(&other).is_none());
        }
        for kind in ["command_execution", "reasoning", "tool_call", "file_change"] {
            let mut other = event.clone();
            other["item"]["type"] = json!(kind);
            assert!(commentary(&other).is_none());
        }
        for field in ["token", "secret", "password", "api_key"] {
            for separator in ["=", ": "] {
                let mut other = event.clone();
                other["item"]["text"] = json!(format!("{field}{separator}DO_NOT_LEAK"));
                assert!(commentary(&other).is_none());
            }
        }
        for body in [
            "/Users/local/file",
            "https://example.org",
            "12345678:abcdefghijklmnopqrstuvwxyz",
            "  ",
        ] {
            let mut other = event.clone();
            other["item"]["text"] = json!(body);
            assert!(commentary(&other).is_none());
        }
        let mut long = event;
        long["item"]["text"] = json!("验".repeat(500));
        assert_eq!(commentary(&long).unwrap(), format!("{}…", "验".repeat(59)));
    }

    #[test]
    fn maps_shell_wrappers_to_fixed_labels_without_logging_arguments() {
        for (cmd, label) in [
            (
                "/bin/zsh -lc 'cd /tmp && /bin/python3 -Bs -m unittest discover'",
                "运行 Python 测试",
            ),
            ("bash -c 'git -C repo diff -- secret.txt'", "检查 Git 差异"),
            (
                "python -B -m scripts.dataset_verify --manifest private.json",
                "核验数据一致性",
            ),
            ("env NAME=private node --test foo", "运行 Node 测试"),
            ("rg private", "搜索项目内容"),
            ("private_tool --secret", "执行本地命令"),
        ] {
            assert_eq!(command_stage(cmd), label);
        }
    }
}
