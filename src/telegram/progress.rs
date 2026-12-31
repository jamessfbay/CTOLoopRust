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
        // Only the poller removes rows, including turns that finished before
        // the first poll. A send in flight can still attach its message ID.
        db.execute(
            "DELETE FROM supervisor_progress WHERE bot=? AND final_notice IS NOT NULL AND message_id IS NULL",
            [self.id],
        )?;
        let mut stmt = db.prepare(
            "SELECT id,owner,message_id,final_notice IS NOT NULL,started,stage,operations
             FROM supervisor_progress p WHERE bot=? AND next_at<=?
             AND (final_notice IS NULL OR NOT EXISTS (
               SELECT 1 FROM mission_notices n WHERE n.bot=p.bot AND n.owner=p.owner
               AND n.mission IS NULL AND n.id<=p.final_notice AND n.sent_id IS NULL))
             ORDER BY id LIMIT 8",
        )?;
        let statuses = stmt
            .query_map(params![self.id, now], |r| {
                let elapsed = (now - r.get::<_, i64>(4)?).max(0);
                let stage: String = r.get(5)?;
                let operations: i64 = r.get(6)?;
                Ok(Status {
                    id: r.get(0)?,
                    owner: r.get(1)?,
                    message: r.get(2)?,
                    finished: r.get(3)?,
                    text: format!(
                        "Codex 运行中 · {:02}:{:02}\n{stage} · 已处理 {operations} 项操作",
                        elapsed / 60,
                        elapsed % 60
                    ),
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
            self.api.request("editMessageText", data, 6)?;
            return Ok(Some(mid));
        }
        if status.finished {
            return Ok(None);
        }
        data["text"] = json!(status.text);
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
