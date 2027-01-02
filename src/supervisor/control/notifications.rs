//! A private, outbound-only feed. Commit the snapshot and its Telegram message
//! together; retries belong to the existing outbox, not to the Issue poller.
use super::{issue_number, redact, status, Inbox, REPOSITORY};
use crate::process::clip;
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::Value;

fn stage_name(stage: &str) -> &'static str {
    match stage {
        "agent:ready" => "已排队",
        "agent:working" => "执行中",
        "agent:paused" => "已暂停",
        "agent:blocked" => "执行受阻",
        "agent:review" => "待复核",
        "agent:done" => "已完成",
        "agent:manual-done" => "GitHub 标记完成（非自动验收）",
        "agent:stopped" => "已停止",
        _ => "未派工",
    }
}

// A retry can start while the previous result is still waiting for delivery.
// Never reuse a message already tied to an earlier result.
fn progress_id(tx: &Transaction<'_>, bot: i64, owner: i64, issue: i64) -> Result<Option<i64>> {
    Ok(tx.query_row(
        "SELECT p.id FROM supervisor_progress p JOIN supervisor_issue_progress i ON i.progress_id=p.id
         WHERE p.bot=? AND p.owner=? AND i.issue=? AND p.final_notice IS NULL",
        params![bot,owner,issue], |r| r.get(0)
    ).optional()?)
}

fn store_progress(
    tx: &Transaction<'_>,
    bot: i64,
    owner: i64,
    issue: i64,
    existing: Option<i64>,
    stage: &str,
    title: &str,
) -> Result<i64> {
    let id = match existing {
        Some(id) => {
            tx.execute(
                "UPDATE supervisor_progress SET stage=?,next_at=0 WHERE id=?",
                params![stage_name(stage), id],
            )?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO supervisor_progress(bot,owner,stage,next_at) VALUES(?,?,?,0)",
                params![bot, owner, stage_name(stage)],
            )?;
            tx.last_insert_rowid()
        }
    };
    tx.execute(
        "INSERT INTO supervisor_issue_progress(progress_id,issue,title,stage,expires_at)
         VALUES(?,?,?,?,CASE WHEN ? THEN unixepoch()+60 END)
         ON CONFLICT(progress_id) DO UPDATE SET title=excluded.title,stage=excluded.stage,expires_at=excluded.expires_at",
        params![id, issue, title, stage, matches!(stage, "" | "agent:paused")],
    )?;
    Ok(id)
}

// A native worker can start before the shared GitHub poller projects agent:working.
pub(in crate::supervisor) fn begin_native_progress(
    db: &mut Connection,
    bot: i64,
    owner: i64,
    issue: i64,
) -> Result<i64> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let running: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM missions WHERE bot=? AND owner=? AND issue=? AND state='running')",
        params![bot, owner, issue],
        |r| r.get(0),
    )?;
    ensure!(running, "Issue turn is no longer running");
    let progress = progress_id(&tx, bot, owner, issue)?;
    let mut title = format!("PERFIT-DEV #{issue} · 执行中");
    if let Some(id) = progress {
        let previous: String = tx.query_row(
            "SELECT title FROM supervisor_issue_progress WHERE progress_id=?",
            [id],
            |r| r.get(0),
        )?;
        if let Some((_, issue_title)) = previous.split_once('\n') {
            title.push('\n');
            title.push_str(issue_title);
        }
    }
    let id = store_progress(&tx, bot, owner, issue, progress, "agent:working", &title)?;
    tx.execute(
        "UPDATE supervisor_progress SET started=unixepoch(),operations=0 WHERE id=?",
        [id],
    )?;
    tx.execute(
        "DELETE FROM supervisor_started_agents WHERE progress_id=?",
        [id],
    )?;
    tx.commit()?;
    Ok(id)
}

pub(super) fn observe(
    tx: &Transaction<'_>,
    bot: i64,
    owner: i64,
    row: &Value,
    announce: bool,
) -> Result<()> {
    let n = issue_number(row)?;
    let state = match row["state"].as_str() {
        Some("open") => "open",
        Some("closed") => "closed",
        _ => anyhow::bail!("invalid Issue state"),
    };
    let previous: Option<(String,String)> = tx.query_row(
        "SELECT github_state,stage FROM supervisor_issue_feed WHERE bot=? AND owner=? AND issue=?",
        params![bot,owner,n],|r| Ok((r.get(0)?,r.get(1)?))
    ).optional()?;
    let mission: Option<i64> = tx
        .query_row(
            "SELECT id FROM missions WHERE bot=? AND owner=? AND issue=?",
            params![bot, owner, n],
            |r| r.get(0),
        )
        .optional()?;
    let stage = mission
        .map(|id| status::project(tx, id))
        .transpose()?
        .unwrap_or("");
    // A stop request invalidates the lease before the child has exited.
    if stage == "agent:stopped"
        && tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM mission_turns WHERE mission=? AND state='running')",
            [mission],
            |r| r.get::<_, bool>(0),
        )?
    {
        return Ok(());
    }
    if previous
        .as_ref()
        .is_some_and(|(s, a)| s == state && a == stage)
    {
        return Ok(());
    }
    tx.execute("INSERT INTO supervisor_issue_feed(bot,owner,issue,github_state,stage) VALUES(?,?,?,?,?)
        ON CONFLICT(bot,owner,issue) DO UPDATE SET github_state=excluded.github_state,stage=excluded.stage",
        params![bot,owner,n,state,stage])?;
    if !announce && previous.is_none() {
        return Ok(());
    }

    let event = match &previous {
        _ if stage == "agent:manual-done" => "Issue 已标记完成",
        None if state == "closed" => "新增 Issue · 已关闭",
        None => "新增 Issue",
        Some((s, _)) if s != state && state == "closed" => "Issue 已关闭",
        Some((s, _)) if s != state => "Issue 已重新打开",
        Some(_) if stage == "agent:done" => "任务已完成",
        Some(_) => "任务状态变化",
    };
    let title = redact(row["title"].as_str().unwrap_or(""));
    let title = clip(&title.split_whitespace().collect::<Vec<_>>().join(" "), 120);
    let progress = progress_id(tx, bot, owner, n)?;
    if state == "open" && matches!(stage, "" | "agent:ready" | "agent:working" | "agent:paused") {
        let label = match stage {
            "" => event,
            "agent:paused" => "已暂停 · 在 Issue 评论 /resume 恢复",
            _ => stage_name(stage),
        };
        store_progress(
            tx,
            bot,
            owner,
            n,
            progress,
            stage,
            &format!("PERFIT-DEV #{n} · {label}\n{title}"),
        )?;
        return Ok(());
    }
    let mut text = format!("PERFIT-DEV #{n} · {event}\n{title}");
    if !stage.is_empty() {
        text.push('\n');
        if let Some((_, old)) = &previous {
            if old != stage {
                text.push_str(stage_name(old));
                text.push_str(" → ");
            }
        }
        text.push_str(stage_name(stage));
        text.push_str(&format!(" ({stage})"));
        if state == "open" {
            text.push_str(match stage {
                "agent:blocked" => "\n排查后在 Issue 评论 /retry 重试。",
                "agent:review" => "\n已返回结果，待核验。评论 /continue 可追加一轮。",
                "agent:done" => "\n本地验收完成，不代表已发布。",
                _ => "",
            });
        }
    }
    if matches!(stage, "agent:done" | "agent:review" | "agent:blocked") {
        let report: Option<String> = tx
            .query_row(
                "SELECT r.report FROM mission_rounds r JOIN missions m ON m.id=r.mission
             WHERE r.mission=? AND r.attempt=m.attempt AND r.published=1",
                [mission],
                |r| r.get(0),
            )
            .optional()?;
        if let Some((_, result)) = report.as_deref().and_then(|s| s.rsplit_once("\nSummary: ")) {
            text.push_str(&format!("\n\n结果：{}", clip(&redact(result), 1100)));
        }
    }
    text.push_str(&format!("\nhttps://github.com/{REPOSITORY}/issues/{n}"));
    // No mission binding: direct Telegram replies must stay in Main Session.
    tx.execute(
        "INSERT INTO mission_notices(bot,owner,message) VALUES(?,?,?)",
        params![bot, owner, text],
    )?;
    if let Some(id) = progress {
        tx.execute(
            "UPDATE supervisor_progress SET final_notice=?,next_at=0 WHERE id=?",
            params![tx.last_insert_rowid(), id],
        )?;
    }
    Ok(())
}

impl Inbox {
    pub(in crate::supervisor) fn notify_new(
        &self,
        tx: &Transaction<'_>,
        bot: i64,
        owner: i64,
        n: i64,
    ) -> Result<()> {
        ensure!(self.rows.contains_key(&n), "missing adopted Issue");
        observe(tx, bot, owner, &self.rows[&n], true)
    }

    pub(in crate::supervisor) fn notify_changes(
        &self,
        db: &mut Connection,
        bot: i64,
        owner: i64,
    ) -> Result<()> {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let initialized = tx.execute(
            "INSERT OR IGNORE INTO supervisor_issue_feed(bot,owner,issue,github_state,stage)
            VALUES(?,?,0,'','')",
            params![bot, owner],
        )? == 0;
        for row in self.rows.values() {
            observe(&tx, bot, owner, row, initialized)?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_start_keeps_agents_when_the_issue_feed_catches_up() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("../schema.sql"))?;
        db.execute(
            "INSERT INTO missions(bot,owner,issue,goal,state,target,updated,creation_key)
             VALUES(1,2,21,'fix','running',1,'','test')",
            [],
        )?;
        let progress = begin_native_progress(&mut db, 1, 2, 21)?;
        db.execute(
            "INSERT INTO supervisor_started_agents(progress_id,thread,role,repository)
             VALUES(?,'project-thread','project','org/repo')",
            [progress],
        )?;
        let tx = db.transaction()?;
        observe(
            &tx,
            1,
            2,
            &serde_json::json!({
                "number":21, "state":"open", "title":"Fix the task",
                "html_url":format!("https://github.com/{REPOSITORY}/issues/21")
            }),
            true,
        )?;
        assert_eq!(progress_id(&tx, 1, 2, 21)?, Some(progress));
        assert_eq!(
            tx.query_row(
                "SELECT count(*) FROM supervisor_started_agents WHERE progress_id=?",
                [progress],
                |r| r.get::<_, i64>(0)
            )?,
            1
        );
        assert_eq!(
            tx.query_row(
                "SELECT title FROM supervisor_issue_progress WHERE progress_id=?",
                [progress],
                |r| r.get::<_, String>(0)
            )?,
            "PERFIT-DEV #21 · 执行中\nFix the task"
        );
        Ok(())
    }

    #[test]
    fn retry_while_blocked_result_is_pending_does_not_reuse_its_message() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("../schema.sql"))?;
        let tx = db.transaction()?;
        let row = serde_json::json!({
            "number": 21, "state": "open", "title": "fix",
            "html_url": format!("https://github.com/{REPOSITORY}/issues/21")
        });
        tx.execute(
            "INSERT INTO missions(bot,owner,issue,goal,state,target,updated,creation_key)
                    VALUES(1,2,21,'fix','running',1,'','a')",
            [],
        )?;
        observe(&tx, 1, 2, &row, true)?;
        let first = progress_id(&tx, 1, 2, 21)?.unwrap();
        tx.execute(
            "UPDATE supervisor_progress SET message_id=777 WHERE id=?",
            [first],
        )?;
        tx.execute("UPDATE missions SET state='blocked' WHERE issue=21", [])?;
        observe(&tx, 1, 2, &row, true)?;
        assert_eq!(progress_id(&tx, 1, 2, 21)?, None);
        tx.execute("UPDATE missions SET state='queued' WHERE issue=21", [])?;
        observe(&tx, 1, 2, &row, true)?;
        let second = progress_id(&tx, 1, 2, 21)?.unwrap();
        assert_ne!(first, second);
        tx.execute("UPDATE missions SET state='running' WHERE issue=21", [])?;
        observe(&tx, 1, 2, &row, true)?;
        assert_eq!(progress_id(&tx, 1, 2, 21)?, Some(second));
        assert!(tx.query_row(
            "SELECT EXISTS(
            SELECT 1 FROM supervisor_progress p JOIN mission_notices n ON n.id=p.final_notice
            WHERE p.id=? AND p.message_id=777 AND n.sent_id IS NULL)",
            [first],
            |r| r.get::<_, bool>(0)
        )?);
        assert!(tx.query_row("SELECT message_id IS NULL AND final_notice IS NULL FROM supervisor_progress WHERE id=?", [second], |r| r.get::<_,bool>(0))?);
        Ok(())
    }
}
