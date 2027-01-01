use super::*;

struct Status {
    id: i64,
    owner: i64,
    message: Option<i64>,
    finished: bool,
    text: String,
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
                    (SELECT count(*) FROM supervisor_started_agents a WHERE a.progress_id=p.id)
             FROM supervisor_progress p LEFT JOIN supervisor_issue_progress i ON i.progress_id=p.id
             LEFT JOIN supervisor_commentary c ON c.progress_id=p.id
             WHERE p.bot=? AND p.next_at<=?
             AND (final_notice IS NULL OR NOT EXISTS (
               SELECT 1 FROM mission_notices n WHERE n.bot=p.bot AND n.owner=p.owner
               AND n.mission IS NULL AND n.id<=p.final_notice AND n.sent_id IS NULL))
             ORDER BY p.next_at,p.id LIMIT 8",
        )?;
        let statuses = stmt
            .query_map(params![self.id, now], |r| {
                let elapsed = (now - r.get::<_, i64>(4)?).max(0);
                let stage: String = r.get(5)?;
                let operations: i64 = r.get(6)?;
                let issue: Option<String> = r.get(7)?;
                let time = format!("{:02}:{:02}", elapsed / 60, elapsed % 60);
                let mut text = match issue {
                    Some(title) if r.get::<_, String>(8)? == "agent:working" => {
                        format!("{title}\n{stage} · 已处理 {operations} 项操作 · {time}")
                    }
                    Some(title) => format!("{title}\n{time}"),
                    None => {
                        let mut text =
                            format!("Codex 运行中 · {time}\n{stage} · 已处理 {operations} 项操作");
                        if self.service.cfg.supervisor.native_codex {
                            let children: i64 = r.get(10)?;
                            text.push_str(&format!(
                                "\n本轮已启动 Agent {} 个（主 1 · 子 {children}）",
                                1 + children
                            ));
                        }
                        text
                    }
                };
                if let Some(body) = r.get::<_, Option<String>>(9)? {
                    text.push_str("\n\n");
                    text.push_str(&body);
                }
                Ok(Status {
                    id: r.get(0)?,
                    owner: r.get(1)?,
                    message: r.get(2)?,
                    finished: r.get(3)?,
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
