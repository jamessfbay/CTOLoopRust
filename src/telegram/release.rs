//! Release previews are temporary. Only the broker can create a binding;
//! a click enqueues the same private Main input as a typed confirmation.
use super::*;
use rusqlite::Connection;

pub(super) fn buttons(db: &Connection, notice: i64) -> Result<Option<V>> {
    let last: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM supervisor_release_prompts
        WHERE notice=? AND last_part=1)",
        [notice],
        |r| r.get(0),
    )?;
    Ok(last.then(|| {
        json!([
            {"text":"确认发布","callback_data":format!("release:y:{notice}")},
            {"text":"取消","callback_data":format!("release:n:{notice}")}
        ])
    }))
}

// In the same transaction as the callback or expiry scan. Use the existing
// retryable deletion queue, including every part of a long preview.
fn retire(db: &Connection, code: &str) -> Result<()> {
    db.execute(
        "INSERT INTO supervisor_progress(bot,owner,message_id,final_notice,next_at)
        SELECT n.bot,n.owner,n.sent_id,0,0 FROM mission_notices n
        JOIN supervisor_release_prompts p ON n.id=p.notice
        WHERE p.code=? AND n.sent_id>0",
        [code],
    )?;
    db.execute(
        "UPDATE mission_notices SET sent_id=COALESCE(sent_id,0),message='发布预览已结束。'
        WHERE id IN (SELECT notice FROM supervisor_release_prompts WHERE code=?)",
        [code],
    )?;
    db.execute(
        "DELETE FROM supervisor_release_prompts WHERE code=?",
        [code],
    )?;
    Ok(())
}

impl Bot<'_> {
    pub(super) fn retire_release_prompts(&self, db: &mut Connection) -> Result<()> {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let codes = tx
            .prepare(
                "SELECT DISTINCT p.code FROM supervisor_release_prompts p
            JOIN supervisor_publications r USING(code)
            WHERE r.bot=? AND (r.status!='pending' OR r.expires<=unixepoch() OR NOT ?)",
            )?
            .query_map(
                params![self.id, self.service.cfg.supervisor.publish.enabled],
                |r| r.get::<_, String>(0),
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for code in codes {
            retire(&tx, &code)?
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn release_callback(
        &self,
        db: &Connection,
        owner: i64,
        mid: Option<i64>,
        key: &str,
    ) -> Result<&'static str> {
        if !self.service.cfg.supervisor.direct_master
            || !self.service.cfg.supervisor.publish.enabled
        {
            return Ok("发布未启用");
        }
        let Some((action, notice)) = key
            .split_once(':')
            .and_then(|(a, id)| Some((a, id.parse::<i64>().ok()?)))
        else {
            return Ok("无效请求");
        };
        let code: Option<String> = db
            .query_row(
                "SELECT r.code FROM supervisor_release_prompts p
            JOIN supervisor_publications r USING(code) JOIN mission_notices n ON n.id=p.notice
            WHERE p.notice=? AND p.last_part=1 AND n.bot=? AND n.owner=? AND n.sent_id=?
            AND r.bot=n.bot AND r.owner=n.owner AND r.status='pending' AND r.expires>unixepoch()",
                params![notice, self.id, owner, mid],
                |r| r.get(0),
            )
            .optional()?;
        let Some(code) = code else {
            return Ok("预览已处理或已过期");
        };
        let ack = match action {
            "y" => {
                crate::supervisor::enqueue(
                    self.service,
                    db,
                    self.id,
                    owner,
                    &format!("/confirm {code}"),
                    crate::config::Provider::Codex,
                )?;
                "已交给 Codex Main 确认，等待执行结果"
            }
            "n" => {
                db.execute(
                    "UPDATE supervisor_publications SET status='cancelled' WHERE code=?",
                    [&code],
                )?;
                "已取消发布"
            }
            _ => return Ok("无效请求"),
        };
        retire(db, &code)?;
        Ok(ack)
    }
}
