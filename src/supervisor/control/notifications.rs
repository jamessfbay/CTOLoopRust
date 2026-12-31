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
        "agent:stopped" => "已停止",
        _ => "未派工",
    }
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
        None if state == "closed" => "新增 Issue · 已关闭",
        None => "新增 Issue",
        Some((s, _)) if s != state && state == "closed" => "Issue 已关闭",
        Some((s, _)) if s != state => "Issue 已重新打开",
        Some(_) if stage == "agent:done" => "任务已完成",
        Some(_) => "任务状态变化",
    };
    let title = redact(row["title"].as_str().unwrap_or(""));
    let title = clip(&title.split_whitespace().collect::<Vec<_>>().join(" "), 120);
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
                "agent:paused" => "\n在 Issue 评论 /resume 恢复。",
                "agent:review" => "\n已达到轮数上限，目标尚未完成。评论 /continue 可追加一轮。",
                "agent:done" => "\n本地验收完成，不代表已发布。",
                _ => "",
            });
        }
    }
    text.push_str(&format!("\nhttps://github.com/{REPOSITORY}/issues/{n}"));
    // No mission binding: direct Telegram replies must stay in Main Session.
    tx.execute(
        "INSERT INTO mission_notices(bot,owner,message) VALUES(?,?,?)",
        params![bot, owner, text],
    )?;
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
