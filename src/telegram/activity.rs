use super::{commands::issue_url, ApiError, Bot};
use crate::{
    config::Repo,
    github::{list, string},
    process::{clip, hash},
    service::STOP,
};
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::Value as V;
use std::{collections::BTreeMap, sync::atomic::Ordering};

#[derive(Serialize, Deserialize, PartialEq)]
struct Snapshot {
    title: String,
    state: String,
    body_hash: String,
    labels: Vec<String>,
    assignees: Vec<String>,
    comments: u64,
}

impl Snapshot {
    fn read(issue: &V) -> Self {
        let values = |field: &str, key: &str| {
            let mut values = list(&issue[field])
                .iter()
                .filter_map(|row| row[key].as_str().map(str::to_owned))
                .collect::<Vec<_>>();
            values.sort_unstable();
            values
        };
        Self {
            title: string(&issue["title"]).into(),
            state: string(&issue["state"]).into(),
            body_hash: hash(string(&issue["body"])),
            labels: values("labels", "name"),
            assignees: values("assignees", "login"),
            comments: issue["comments"].as_u64().unwrap_or_default(),
        }
    }

    fn changes(&self, before: Option<&Self>) -> String {
        let Some(before) = before else {
            return "Issue 已更新".into();
        };
        let mut changes = vec![];
        if self.state != before.state {
            changes.push(if self.state == "closed" {
                "已关闭"
            } else {
                "已重新打开"
            });
        }
        if self.comments != before.comments {
            changes.push(if self.comments > before.comments {
                "有新评论"
            } else {
                "评论数已变化"
            });
        }
        if self.labels != before.labels {
            changes.push("标签已变化");
        }
        if self.assignees != before.assignees {
            changes.push("负责人已变化");
        }
        if self.title != before.title || self.body_hash != before.body_hash {
            changes.push("标题或正文已编辑");
        }
        if changes.is_empty() {
            "Issue 已更新".into()
        } else {
            changes.join(" · ")
        }
    }
}

fn timestamp(value: &V) -> Result<i64> {
    Ok(DateTime::parse_from_rfc3339(string(value))?.timestamp())
}

impl Bot<'_> {
    pub(super) fn poll_activity(&self) -> Result<()> {
        let db = self.service.db.conn()?;
        let mut subscriptions = db.prepare(
            "SELECT repository, chat_id, subscribed_at FROM telegram_subscriptions WHERE bot_id=?",
        )?;
        let subscriptions = subscriptions
            .query_map([self.id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut start_by_repo = BTreeMap::new();
        for (repo, chat, since) in subscriptions {
            if !self.allowed(chat) || self.service.cfg.repo(Some(&repo)).is_err() {
                db.execute(
                    "DELETE FROM telegram_subscriptions WHERE bot_id=? AND repository=? AND chat_id=?",
                    params![self.id, repo, chat],
                )?;
                continue;
            }
            start_by_repo
                .entry(repo)
                .and_modify(|old: &mut i64| *old = (*old).min(since))
                .or_insert(since);
        }
        let mut failures = vec![];
        for (repo, since) in start_by_repo {
            if STOP.load(Ordering::Relaxed) {
                break;
            }
            if let Err(e) = self.poll_repo(self.service.cfg.repo(Some(&repo))?, since) {
                failures.push(format!("{repo}: {e}"));
            }
        }
        ensure!(failures.is_empty(), "{}", failures.join(", "));
        Ok(())
    }

    fn poll_repo(&self, repo: &Repo, since: i64) -> Result<()> {
        const PAGE_SIZE: usize = 100;
        let mut db = self.service.db.conn()?;
        let through = Utc::now().timestamp();
        let checked: Option<i64> = db
            .query_row(
                "SELECT checked_through FROM telegram_issue_polls WHERE bot_id=? AND repository=?",
                params![self.id, repo.repository],
                |r| r.get(0),
            )
            .optional()?;
        let from = checked.map_or(since - 1, |t| (t - 5).max(since - 1));
        let date = DateTime::from_timestamp(from, 0).context("invalid Issue polling cursor")?;
        let since_field = format!("since={}", date.to_rfc3339_opts(SecondsFormat::Secs, true));
        for page in 1.. {
            if STOP.load(Ordering::Relaxed) {
                return Ok(());
            }
            let rows = repo.issue_page(
                "",
                page,
                PAGE_SIZE,
                &["state=all", "sort=updated", "direction=asc", &since_field],
            )?;
            let tx = db.transaction()?;
            for issue in rows.iter().filter(|v| v.get("pull_request").is_none()) {
                let updated_at = timestamp(&issue["updated_at"])?;
                if (since..=through).contains(&updated_at) {
                    self.record_issue(&tx, &repo.repository, issue, updated_at)?;
                }
            }
            tx.commit()?;
            if rows.len() < PAGE_SIZE {
                break;
            }
        }
        db.execute(
            "INSERT INTO telegram_issue_polls(bot_id, repository, checked_through) VALUES(?1, ?2, ?3)
             ON CONFLICT(bot_id, repository) DO UPDATE SET checked_through=excluded.checked_through",
            params![self.id, repo.repository, through],
        )?;
        Ok(())
    }

    fn record_issue(&self, tx: &Transaction, repo: &str, issue: &V, updated_at: i64) -> Result<()> {
        let number = issue["number"]
            .as_i64()
            .filter(|n| *n > 0)
            .context("invalid Issue number")?;
        let created_at = timestamp(&issue["created_at"])?;
        let snapshot = Snapshot::read(issue);
        let previous = tx
            .query_row(
                "SELECT updated_at, snapshot FROM telegram_issue_snapshots
             WHERE bot_id=? AND repository=? AND issue_number=?",
                params![self.id, repo, number],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        let prev = previous
            .as_ref()
            .map(|(_, value)| serde_json::from_str::<Snapshot>(value))
            .transpose()?;
        if let (Some((seen_at, _)), Some(before)) = (&previous, prev.as_ref()) {
            if *seen_at > updated_at || (*seen_at == updated_at && before == &snapshot) {
                return Ok(());
            }
        }
        let changed = snapshot.changes(prev.as_ref());
        let details = format!(
            "{repo} #{number} {}\n状态 {} · 评论 {}\n{}",
            clip(&snapshot.title, 150),
            snapshot.state,
            snapshot.comments,
            issue_url(repo, number),
        );
        tx.execute(
            "INSERT INTO telegram_issue_snapshots(bot_id, repository, issue_number, updated_at, snapshot)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(bot_id, repository, issue_number) DO UPDATE
             SET updated_at=excluded.updated_at, snapshot=excluded.snapshot",
            params![self.id, repo, number, updated_at, serde_json::to_string(&snapshot)?],
        )?;
        tx.execute(
            "INSERT INTO telegram_outbox(bot_id, repository, chat_id, message)
             SELECT bot_id, repository, chat_id, CASE
                 WHEN ?3 >= subscribed_at AND ?4 THEN '新建 Issue' || char(10) || ?6
                 ELSE ?7 || char(10) || ?6 END
             FROM telegram_subscriptions
             WHERE bot_id=?1 AND repository=?2 AND subscribed_at<=?5",
            params![
                self.id,
                repo,
                created_at,
                prev.is_none(),
                updated_at,
                details,
                changed
            ],
        )?;
        Ok(())
    }

    pub(super) fn deliver_activity(&self) -> Result<()> {
        let mut db = self.service.db.conn()?;
        let mut statement = db.prepare(
            "SELECT id, chat_id, message FROM (
                 SELECT id, chat_id, message, row_number() OVER (PARTITION BY chat_id ORDER BY id) AS rank
                 FROM telegram_outbox WHERE bot_id=? AND retry_at<=?
             ) WHERE rank<=8 ORDER BY id LIMIT 80",
        )?;
        let pending = statement
            .query_map(params![self.id, Utc::now().timestamp()], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(statement);
        self.send_activity_batches(&mut db, pending)
    }

    fn send_activity_batches(
        &self,
        db: &mut rusqlite::Connection,
        pending: Vec<(i64, i64, String)>,
    ) -> Result<()> {
        let mut batches = BTreeMap::<i64, (Vec<i64>, String)>::new();
        for (id, chat, message) in pending {
            if !self.allowed(chat) {
                continue;
            }
            let (ids, text) = batches.entry(chat).or_default();
            if text.encode_utf16().count() + message.encode_utf16().count() + 2 <= 3900 {
                if !ids.is_empty() {
                    text.push_str("\n\n");
                }
                ids.push(id);
                text.push_str(&message);
            }
        }
        for (chat, (ids, text)) in batches {
            if STOP.load(Ordering::Relaxed) {
                break;
            }
            if ids.is_empty() {
                continue;
            }
            if let Err(error) = self.send(chat, &text) {
                let response = error.downcast_ref::<ApiError>();
                if response.is_some_and(|r| r.code == 403) {
                    db.execute(
                        "DELETE FROM telegram_subscriptions WHERE bot_id=? AND chat_id=?",
                        params![self.id, chat],
                    )?;
                    continue;
                }
                let delay = response
                    .and_then(|r| r.retry_after)
                    .unwrap_or(30)
                    .clamp(1, 3600);
                let tx = db.transaction()?;
                for id in ids {
                    tx.execute(
                        "UPDATE telegram_outbox SET retry_at=? WHERE id=?",
                        params![Utc::now().timestamp() + delay, id],
                    )?;
                }
                tx.commit()?;
                eprintln!("telegram activity: {error}");
                if response.is_some_and(|r| r.code == 429) {
                    break;
                }
                continue;
            }
            let tx = db.transaction()?;
            for id in ids {
                tx.execute("DELETE FROM telegram_outbox WHERE id=?", [id])?;
            }
            tx.commit()?;
        }
        Ok(())
    }
}
