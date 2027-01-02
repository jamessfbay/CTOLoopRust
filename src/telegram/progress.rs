use super::*;
use rusqlite::Connection;
use std::collections::BTreeMap;

struct Status {
    id: i64,
    owner: i64,
    message: Option<i64>,
    finished: bool,
    text: String,
}

#[derive(Default)]
struct ProjectAgents {
    coordinator: Option<String>,
    provider: crate::config::Provider,
    workers: SubAgents,
}

#[derive(Default)]
struct SubAgents {
    ids: Vec<String>,
    active: usize,
}

impl SubAgents {
    fn push(&mut self, thread: String, active: bool) {
        self.ids.push(thread);
        self.active += usize::from(active);
    }

    fn append(&self, text: &mut String, role: &str, provider: crate::config::Provider) {
        if provider == crate::config::Provider::Grok && self.ids.is_empty() {
            text.push_str(&format!("\n  {role} Sub Agent · 暂未收到线程 ID"));
            return;
        }
        let estimate = if provider != crate::config::Provider::Codex && self.active > 0 {
            "（估计）"
        } else {
            ""
        };
        text.push_str(&format!(
            "\n  {role} Sub Agent 已启动 {} · 执行中 {}{estimate}",
            self.ids.len(),
            self.active
        ));
        if !self.ids.is_empty() {
            text.push_str(&format!("\n  {}", session_ids(&self.ids)));
        }
    }
}

fn session_id(thread: &str) -> String {
    let suffix = thread
        .get(thread.len().saturating_sub(8)..)
        .unwrap_or(thread);
    format!("…{suffix}")
}

fn session_ids(threads: &[String]) -> String {
    const VISIBLE: usize = 6;
    let mut ids = threads
        .iter()
        .take(VISIBLE)
        .map(|t| session_id(t))
        .collect::<Vec<_>>()
        .join("、");
    if threads.len() > VISIBLE {
        ids.push_str(&format!(" 等 {} 个", threads.len()));
    }
    ids
}

pub(super) fn append_sessions(
    db: &Connection,
    progress: i64,
    main: Option<&str>,
    text: &mut String,
) -> rusqlite::Result<()> {
    let mut statement = db.prepare(
        "SELECT thread,role,repository,active,provider FROM supervisor_started_agents WHERE progress_id=? ORDER BY thread",
    )?;
    let mut rows = statement.query([progress])?;
    let mut advisors = SubAgents::default();
    let mut projects = BTreeMap::<String, ProjectAgents>::new();
    let mut children = 0;
    let mut unknown = 0;
    while let Some(row) = rows.next()? {
        let thread: String = row.get(0)?;
        let role: String = row.get(1)?;
        let repository: Option<String> = row.get(2)?;
        let active = row.get(3)?;
        children += 1;
        match (role.as_str(), repository) {
            ("advisor", _) => advisors.push(thread, active),
            ("project", Some(repo)) => {
                let entry = projects.entry(repo).or_default();
                entry.coordinator = Some(thread);
                entry.provider =
                    crate::config::Provider::parse(&row.get::<_, String>(4)?).unwrap_or_default();
            }
            ("worker", Some(repo)) => projects
                .entry(repo)
                .or_default()
                .workers
                .push(thread, active),
            _ => unknown += 1,
        }
    }

    let (provider, routing): (String, Option<String>) = db.query_row(
        "SELECT provider,routing FROM supervisor_progress WHERE id=?",
        [progress],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let plan = routing
        .as_deref()
        .and_then(|s| serde_json::from_str::<crate::supervisor::routing::Plan>(s).ok());
    let main_provider = crate::config::Provider::parse(&provider).unwrap_or_default();
    let label = main_provider.label();
    let main_id = main.map_or_else(|| "启动中".to_owned(), session_id);
    let subagents = advisors.ids.len()
        + projects
            .values()
            .map(|p| p.workers.ids.len())
            .sum::<usize>();
    let count_label = if main_provider == crate::config::Provider::Grok
        || projects
            .values()
            .any(|p| p.provider == crate::config::Provider::Grok)
    {
        "本轮已记录"
    } else {
        "本轮已启动"
    };
    text.push_str(&format!(
        "\n{count_label} Agent {} 个 · 其中 Sub Agent {subagents} 个 · {label}\n主 Session {main_id} · Agent {} 个",
        1 + children,
        1 + advisors.ids.len()
    ));
    advisors.append(text, "顾问", main_provider);
    if let Some(plan) = &plan {
        text.push_str(&format!("\n  配置 · {}", plan.main.describe()));
    }
    if projects.is_empty() {
        text.push_str("\n项目子 Session 尚未启动 · Agent 0 个");
    }
    for (repo, project) in projects {
        let label = clip(&repo, 80);
        let engine = project.provider.label();
        let coordinator = usize::from(project.coordinator.is_some());
        let project_id = project
            .coordinator
            .as_deref()
            .map_or_else(|| "ID 暂不可用".to_owned(), session_id);
        text.push_str(&format!(
            "\n项目子 Session {label} {project_id} · {engine} · Agent {} 个",
            coordinator + project.workers.ids.len()
        ));
        project.workers.append(text, "Worker", project.provider);
        if let Some(route) = plan.as_ref().and_then(|p| p.projects.get(&repo)) {
            text.push_str(&format!("\n  配置 · {}", route.describe()));
        }
    }
    if unknown > 0 {
        text.push_str(&format!("\n未分类子 Agent {unknown} 个"));
    }
    Ok(())
}

impl Bot<'_> {
    pub(super) fn deliver_progress(&self) -> Result<()> {
        if !self.service.cfg.supervisor.enabled {
            return Ok(());
        }
        let db = self.service.db.conn()?;
        let now = Utc::now().timestamp();
        // Passive and paused Issues do not have a running task to conclude them.
        db.execute(
            "UPDATE supervisor_progress SET final_notice=0,next_at=0 WHERE bot=? AND final_notice IS NULL
             AND id IN (SELECT progress_id FROM supervisor_issue_progress WHERE expires_at<=?)",
            params![self.id,now],
        )?;
        // Only the poller removes rows, including turns that finished before
        // the first poll. A send in flight can still attach its message ID.
        db.execute(
            "DELETE FROM supervisor_progress WHERE bot=? AND final_notice IS NOT NULL AND message_id IS NULL",
            [self.id],
        )?;
        let mut stmt = db.prepare(
            "SELECT p.id,p.owner,p.message_id,p.final_notice IS NOT NULL,p.started,p.stage,p.operations,i.title,i.stage,c.body,
                    live.thread,p.provider
             FROM supervisor_progress p LEFT JOIN supervisor_issue_progress i ON i.progress_id=p.id
             LEFT JOIN supervisor_commentary c ON c.progress_id=p.id
             LEFT JOIN supervisor_live_sessions live ON live.bot=p.bot AND live.owner=p.owner AND live.issue=COALESCE(i.issue,0)
             WHERE p.bot=? AND p.next_at<=?
             AND (final_notice IS NULL OR NOT EXISTS (
               SELECT 1 FROM mission_notices n WHERE n.bot=p.bot AND n.owner=p.owner
               AND n.mission IS NULL AND n.id<=p.final_notice AND n.sent_id IS NULL))
             ORDER BY p.next_at,p.id LIMIT 8",
        )?;
        let statuses = stmt
            .query_map(params![self.id, now], |r| {
                let id = r.get(0)?;
                let finished: bool = r.get(3)?;
                let elapsed = (now - r.get::<_, i64>(4)?).max(0);
                let stage: String = r.get(5)?;
                let operations: i64 = r.get(6)?;
                let issue: Option<String> = r.get(7)?;
                let working = issue.is_none() || r.get::<_, String>(8)? == "agent:working";
                let time = format!("{:02}:{:02}", elapsed / 60, elapsed % 60);
                let mut text = match issue {
                    Some(title) if working => {
                        format!("{title}\n{stage} · 已处理 {operations} 项操作 · {time}")
                    }
                    Some(title) => format!("{title}\n{time}"),
                    None => {
                        let label = crate::config::Provider::parse(&r.get::<_, String>(11)?)
                            .unwrap_or_default()
                            .label();
                        format!("{label} 运行中 · {time}\n{stage} · 已处理 {operations} 项操作")
                    }
                };
                if working && !finished && self.service.cfg.supervisor.native_codex {
                    let thread: Option<String> = r.get(10)?;
                    append_sessions(&db, id, thread.as_deref(), &mut text)?;
                }
                if let Some(body) = r.get::<_, Option<String>>(9)? {
                    text.push_str("\n\n");
                    text.push_str(&body);
                }
                Ok(Status {
                    id,
                    owner: r.get(1)?,
                    message: r.get(2)?,
                    finished,
                    text,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for status in statuses {
            if !self.allowed(status.owner)
                || (!status.finished && !self.service.cfg.supervisor.direct_master)
            {
                continue;
            }
            match self.sync_progress(&status) {
                Ok(Some(mid)) => {
                    db.execute(
                        "UPDATE supervisor_progress SET message_id=?, next_at=CASE WHEN final_notice IS NULL THEN ? ELSE 0 END WHERE id=?",
                        params![mid, now + 5, status.id],
                    )?;
                }
                Ok(None) => {
                    db.execute("DELETE FROM supervisor_progress WHERE id=?", [status.id])?;
                }
                Err(err) => {
                    let delay = err
                        .downcast_ref::<ApiError>()
                        .and_then(|e| e.retry_after)
                        .unwrap_or(15);
                    db.execute(
                        "UPDATE supervisor_progress SET next_at=? WHERE id=?",
                        params![now + delay.clamp(1, 3600), status.id],
                    )?;
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    fn sync_progress(&self, status: &Status) -> Result<Option<i64>> {
        let mut data = json!({"chat_id":status.owner});
        if let Some(mid) = status.message {
            data["message_id"] = json!(mid);
            if status.finished {
                self.api.request("deleteMessage", data, 6)?;
                return Ok(None);
            }
            data["text"] = json!(status.text);
            data["link_preview_options"] = json!({"is_disabled":true});
            self.api.request("editMessageText", data, 6)?;
            return Ok(Some(mid));
        }
        if status.finished {
            return Ok(None);
        }
        data["text"] = json!(status.text);
        data["link_preview_options"] = json!({"is_disabled":true});
        data["disable_notification"] = json!(true);
        let result = self.api.request("sendMessage", data, 6)?;
        Ok(Some(
            result["message_id"]
                .as_i64()
                .filter(|id| *id > 0)
                .context("missing progress message id")?,
        ))
    }
}
