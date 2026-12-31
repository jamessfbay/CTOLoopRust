//! Local observability, never an authority for executing or retrying work.
mod activity;
use super::{codex, now, progress, Mission, Service};
use anyhow::{ensure, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

// Concurrent project workers share a timeline. Supervisor holds the runtime process lock.
static WRITES: Mutex<()> = Mutex::new(());

fn directory(s: &Service, issue: i64) -> Result<PathBuf> {
    let mut path = s.config_path.parent().context("runtime root")?.to_owned();
    for component in ["logs", "issues", &issue.to_string()] {
        path.push(component);
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
        let meta = fs::symlink_metadata(&path)?;
        ensure!(
            meta.is_dir() && meta.mode() & 0o077 == 0,
            "unsafe log directory"
        );
    }
    Ok(path)
}

fn append(path: &Path, line: &str) -> Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.nlink() == 1 && meta.mode() & 0o077 == 0,
        "unsafe log file"
    );
    writeln!(file, "{line}")?;
    Ok(())
}

fn filename(role: &str) -> Result<String> {
    if role == "master" {
        return Ok("master.jsonl".into());
    }
    let (kind, repo) = role.split_once(':').context("role")?;
    let (_, repo) = repo.split_once('/').context("repository")?;
    let (name, suffix) = repo
        .split_once(':')
        .map_or((repo, String::new()), |(name, n)| (name, format!("-{n}")));
    let file = format!("{name}-{kind}{suffix}.jsonl");
    ensure!(
        file.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "unsafe log name"
    );
    Ok(file)
}

fn action_label(info: &Value) -> String {
    let mut label = info["stage"].as_str().unwrap_or("工具操作").to_owned();
    if let Some(n) = info["command_no"].as_u64() {
        label.push_str(&format!(" · C{n}"));
    }
    if let Some(n) = info["repeat_count"].as_u64() {
        label.push_str(&format!(" · 连续 {n} 次"));
    }
    if let Some(n) = info["failure_streak"].as_u64() {
        label.push_str(&format!(" · 失败 {n} 次"));
    }
    label
}

fn timeline_event(kind: &str, info: &Value) -> Option<String> {
    let mut text = match kind {
        "step.started" => "开始".to_owned(),
        "step.returned" => "已返回".to_owned(),
        "step.failed" => "步骤失败".to_owned(),
        "step.interrupted" => "已中断".to_owned(),
        "review.verdict" => if info["passed"] == true {
            "独立复核通过"
        } else {
            "独立复核未通过"
        }
        .to_owned(),
        "activity.quiet" => format!("注意：{} 秒无新 CLI 事件，仍在等待", info["seconds"]),
        "activity.warning" => format!(
            "注意：{}{}",
            if info["repeat_count"] == 3 {
                "同一命令连续执行 3 次 "
            } else {
                ""
            },
            if info["failure_streak"] == 3 {
                "连续 3 次命令失败"
            } else {
                ""
            }
        ),
        "turn.completed" => format!(
            "Token 输入 {}（含缓存 {}） · 输出 {}",
            info["input_tokens"]
                .as_u64()
                .map_or("?".to_owned(), |n| n.to_string()),
            info["cached_input_tokens"]
                .as_u64()
                .map_or("?".to_owned(), |n| n.to_string()),
            info["output_tokens"]
                .as_u64()
                .map_or("?".to_owned(), |n| n.to_string())
        ),
        "item.started" | "item.completed" | "item.failed" => {
            if info["stage"] == "agent_message" {
                return None;
            }
            let status = if kind == "item.started" {
                "开始"
            } else if kind == "item.failed"
                || info["status"] == "failed"
                || info["failure_streak"].is_number()
            {
                "失败"
            } else {
                "返回"
            };
            format!("{} · {status}", action_label(info))
        }
        "turn.started" | "thread.started" => return None,
        _ => format!("{kind} {info}"),
    };
    if let Some(code) = info["exit_code"].as_i64() {
        text.push_str(&format!(" · exit={code}"));
    }
    if let Some(reason) = info["reason"].as_str() {
        text.push_str(&format!(" · {reason}"));
    }
    if let Some(n) = info["files"].as_u64() {
        text.push_str(&format!(" · {n} 个文件"));
    }
    if let Some(n) = info["commands"].as_u64() {
        text.push_str(&format!(
            " · {n} 条命令，{} 次失败",
            info["failed_commands"]
        ));
    }
    if let Some(ms) = info["elapsed_ms"]
        .as_u64()
        .or_else(|| info["duration_ms"].as_u64())
    {
        text.push_str(&format!(" · {ms} ms"));
    } else if let Some(ms) = info["observed_ms"].as_u64().filter(|ms| *ms >= 400) {
        text.push_str(&format!(" · 观测间隔 {ms} ms"));
    }
    Some(text)
}

pub(super) struct Turn<'a> {
    service: &'a Service,
    db: &'a Connection,
    pub(super) issue: i64,
    attempt: i64,
    round: i64,
    id: i64,
    role: &'a str,
    operation: &'a str,
    start: Instant,
    activity: activity::Activity,
}

impl<'a> Turn<'a> {
    pub fn new(
        service: &'a Service,
        db: &'a Connection,
        issue: i64,
        job: &Mission,
        id: i64,
        role: &'a str,
        operation: &'a str,
    ) -> Self {
        Self {
            service,
            db,
            issue,
            attempt: job.attempt,
            round: job.round,
            id,
            role,
            operation,
            start: Instant::now(),
            activity: activity::Activity::default(),
        }
    }

    fn write(&self, at: &str, event: &str, info: Value) -> Result<()> {
        let _guard = WRITES.lock().unwrap_or_else(|e| e.into_inner());
        let dir = directory(self.service, self.issue)?;
        let file = filename(self.role)?;
        let row = json!({"at":at, "issue":self.issue, "attempt":self.attempt, "round":self.round,
            "turn_id":self.id,"role":self.role,"operation":self.operation,"event":event,"details":info});
        append(&dir.join(&file), &row.to_string())?;
        if let Some(line) = timeline_event(event, &info) {
            let stamp = chrono::DateTime::parse_from_rfc3339(at)
                .map(|t| t.to_utc().format("%Y-%m-%d %H:%M:%SZ").to_string())
                .unwrap_or_else(|_| at.to_owned());
            append(
                &dir.join("timeline.log"),
                &format!(
                    "{stamp} r{} a{} #{} {} · {line}",
                    self.round,
                    self.attempt,
                    self.id,
                    self.role_label()
                ),
            )?;
        }
        Ok(())
    }

    pub fn event(&self, event: &str, info: Value) {
        if self.write(&now(), event, info).is_err() {
            eprintln!(
                "supervisor #{}: issue journal unavailable for turn {}",
                self.issue, self.id
            );
        }
    }

    fn role_label(&self) -> String {
        match self.role.split_once(':') {
            Some((kind, repo)) => {
                let project = repo.rsplit('/').next().unwrap_or(repo);
                match (kind, project.split_once(':')) {
                    ("worker", Some((name, n))) => format!("{name} Worker {n}"),
                    ("review", _) => format!("{project} Reviewer"),
                    ("verify", _) => format!("{project} 验收"),
                    _ => format!("{project} Project"),
                }
            }
            None => "Issue Master".to_owned(),
        }
    }

    pub fn progress(&self, label: &str, completed: bool) {
        if !self.service.cfg.supervisor.issue_notifications() {
            return;
        }
        let role = self.role_label();
        let stage = format!("第 {} 轮 · {role} · {label}", self.round);
        if self.db.execute(
            "UPDATE supervisor_progress SET stage=?,operations=operations+?
             WHERE final_notice IS NULL AND id IN (
                SELECT i.progress_id FROM supervisor_issue_progress i JOIN missions m ON m.issue=i.issue
                WHERE m.issue=? AND m.attempt=? AND m.state='running' AND i.stage='agent:working'
                AND m.bot=supervisor_progress.bot AND m.owner=supervisor_progress.owner)",
            rusqlite::params![stage,completed,self.issue,self.attempt],
        ).is_err() {
            eprintln!("supervisor #{}: progress unavailable",self.issue);
        }
    }

    pub fn end(&self, status: &str, elapsed: Duration, error: Option<&anyhow::Error>) {
        let mut info = json!({"elapsed_ms":elapsed.as_millis()});
        if self.activity.count > 0 {
            info["commands"] = json!(self.activity.count);
            info["failed_commands"] = json!(self.activity.failed);
        }
        if let Some(error) = error {
            let text = error.to_string();
            info["reason"] = json!(if text.contains("timed out") {
                "timeout"
            } else if status == "interrupted" {
                "interrupted"
            } else if self.operation == "verify" {
                "validation_failed"
            } else if self.operation == "attachment" {
                "attachment_failed"
            } else {
                "codex_failed"
            });
        }
        self.event(&format!("step.{status}"), info);
    }

    fn update_commentary(&self, event: &Value) {
        if !self.service.cfg.supervisor.issue_notifications() {
            return;
        }
        let Some(text) = progress::commentary(event) else {
            return;
        };
        // The most recent speaker may differ from the worker executing a tool now.
        let body = format!("{}：{}", self.role_label(), text);
        if self
            .db
            .execute(
                "INSERT INTO supervisor_commentary(progress_id,body)
             SELECT p.id,? FROM supervisor_progress p
             JOIN supervisor_issue_progress i ON i.progress_id=p.id
             JOIN missions m ON m.issue=i.issue AND m.bot=p.bot AND m.owner=p.owner
             WHERE m.issue=? AND m.attempt=? AND m.state='running'
             AND i.stage='agent:working' AND p.final_notice IS NULL
             ON CONFLICT(progress_id) DO UPDATE SET body=excluded.body WHERE body!=excluded.body",
                rusqlite::params![body, self.issue, self.attempt],
            )
            .is_err()
        {
            eprintln!("supervisor #{}: commentary unavailable", self.issue);
        }
    }

    // Project only recognized fields. In particular never journal argv, output, model text,
    // reasoning, attachment URLs, or fields added by future versions of the CLI.
    pub fn observe(&mut self, event: Option<&Value>) {
        let at = self.start.elapsed();
        self.activity.received(at);
        let Some(v) = event else {
            return self.event("event.skipped", json!({"reason":"invalid_or_oversize"}));
        };
        let kind = v["type"].as_str().unwrap_or_default();
        let item = &v["item"];
        let mut info = json!({});
        match kind {
            "thread.started" => {
                if let Some(id) = v["thread_id"].as_str().filter(|s| codex::valid_uuid(s)) {
                    info["thread_id"] = json!(id);
                }
            }
            "turn.completed" => {
                for key in ["input_tokens", "cached_input_tokens", "output_tokens"] {
                    if let Some(count) = v["usage"][key].as_u64() {
                        info[key] = json!(count);
                    }
                }
            }
            "turn.started" | "error" | "turn.failed" | "turn.aborted" | "turn.cancelled" => (),
            "item.started" | "item.completed" | "item.failed" => {
                if let Some((stage, ended)) = progress::stage(v) {
                    info["stage"] = json!(stage);
                    self.activity.record(v, &mut info, at);
                    if info["repeat_warning"] == true || info["failure_warning"] == true {
                        self.event("activity.warning",json!({"repeat_count":info["repeat_count"],"failure_streak":info["failure_streak"],"command_no":info["command_no"]}));
                    }
                    self.progress(&action_label(&info), ended);
                } else if item["type"] == "agent_message" {
                    self.update_commentary(v);
                    info["stage"] = json!("agent_message");
                } else {
                    return;
                }
                if let Some(code) = item["exit_code"].as_i64() {
                    info["exit_code"] = json!(code);
                }
                if let Some(changes) = item["changes"].as_array() {
                    info["files"] = json!(changes.len());
                }
                if let Some(status) = item["status"]
                    .as_str()
                    .filter(|s| matches!(*s, "failed" | "completed" | "in_progress" | "declined"))
                {
                    info["status"] = json!(status);
                }
            }
            _ => return,
        }
        self.event(kind, info);
    }

    pub fn check_idle(&mut self) {
        if let Some(seconds) = self.activity.quiet(self.start.elapsed()) {
            self.event("activity.quiet", json!({"seconds":seconds}));
            self.progress("超过 120 秒无新 CLI 事件，仍在等待", false);
        }
    }

    pub fn validation(&self, index: usize, name: &str, receipt: Option<(i32, u128)>) {
        let label = match name {
            "api-tests" => "API 测试".to_owned(),
            "landing-and-deploy-tests" => "静态站与部署测试".to_owned(),
            _ => format!("验收检查 {index}"),
        };
        self.progress(&label, receipt.is_some());
        if let Some((code, ms)) = receipt {
            self.event(
                if code == 0 {
                    "item.completed"
                } else {
                    "item.failed"
                },
                json!({
                    "stage":label,"check_index":index,"elapsed_ms":ms,"exit_code":code
                }),
            );
        } else {
            self.event("item.started", json!({"stage":label,"check_index":index}));
        }
    }
}

fn summary(s: &Service, db: &Connection, mission: i64, recovery_time: Option<&str>) -> Result<()> {
    let Some((issue, state, attempt, rounds, target)) = db.query_row(
        "SELECT issue,state,attempt,round,target FROM missions WHERE id=? AND issue IS NOT NULL",
        [mission], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?))
    ).optional()? else {return Ok(())};
    let dir = directory(s, issue)?;
    let timeline = dir.join("timeline.log");
    let backfill = recovery_time.is_some() && !timeline.try_exists()?;
    let mut recovered = false;
    let mut doc = tempfile::NamedTempFile::new_in(&dir)?;
    writeln!(doc, "# PERFIT-DEV #{issue}\n\nState: {state} | Attempt: {attempt} | Verified rounds: {rounds}/{target}\n\n[Issue and handoff reports](https://github.com/jamessfbay/PERFIT-DEV/issues/{issue})\n\nTurn return does not imply verification. Times are UTC.\n\n| Round | Attempt | Turn | Role | State | Start | Finish |\n|---|---|---|---|---|---|---|")?;
    let mut stmt = db.prepare("SELECT id,round,attempt,role,state,started,finished FROM mission_turns WHERE mission=? ORDER BY id")?;
    let mut rows = stmt.query([mission])?;
    while let Some(r) = rows.next()? {
        let role: String = r.get(3)?;
        let log = Turn {
            service: s,
            db,
            issue,
            id: r.get(0)?,
            round: r.get(1)?,
            attempt: r.get(2)?,
            role: &role,
            operation: "history",
            start: Instant::now(),
            activity: activity::Activity::default(),
        };
        let status: String = r.get(4)?;
        let start: String = r.get(5)?;
        let end: Option<String> = r.get(6)?;
        writeln!(
            doc,
            "| {} | {} | {} | [{}]({}) | {} | {} | {} |",
            log.round,
            log.attempt,
            log.id,
            role,
            filename(&role)?,
            status,
            start,
            end.as_deref().unwrap_or("-")
        )?;
        if backfill {
            log.write(
                end.as_ref().unwrap_or(&start),
                "history.snapshot",
                json!({"started":start,"finished":end,"state":status}),
            )?;
        } else if status == "interrupted"
            && recovery_time.is_some()
            && end.as_deref() == recovery_time
        {
            log.write(
                &now(),
                "step.interrupted",
                json!({"reason":"supervisor_restart"}),
            )?;
            recovered = true;
        }
    }
    doc.persist(dir.join("summary.md"))?;
    if recovery_time.is_none() || backfill || recovered {
        append(
            &timeline,
            &format!(
                "{} a{attempt} mission.{state} verified_rounds={rounds}/{target}",
                now()
            ),
        )?;
    }
    Ok(())
}

pub(super) fn finish(s: &Service, db: &Connection, job: &Mission) {
    if summary(s, db, job.id, None).is_err() {
        eprintln!("supervisor mission {}: issue summary unavailable", job.id);
    }
}

pub(super) fn recover(s: &Service, db: &Connection, recovery_time: &str) {
    let result = (|| -> Result<()> {
        let mut stmt = db.prepare("SELECT id FROM missions WHERE issue IS NOT NULL")?;
        for row in stmt.query_map([], |r| r.get::<_, i64>(0))? {
            let id = row?;
            if summary(s, db, id, Some(recovery_time)).is_err() {
                eprintln!("supervisor mission {id}: issue journal recovery unavailable");
            }
        }
        Ok(())
    })();
    if result.is_err() {
        eprintln!("supervisor: issue journal recovery unavailable");
    }
}
