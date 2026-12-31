//! Only an owner's new, standalone Issue comments are commands. Labels are a
//! projection, never authority to restart an existing mission or publish code.
use super::*;
use crate::{db::now, service::Service};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

const LABELS: [&str; 7] = [
    "agent:ready",
    "agent:working",
    "agent:paused",
    "agent:blocked",
    "agent:stopped",
    "agent:review",
    "agent:done",
];

pub(super) fn has_label(row: &Value, name: &str) -> bool {
    row["labels"]
        .as_array()
        .is_some_and(|v| v.iter().any(|l| l["name"] == name))
}

pub(super) fn already_managed(row: &Value) -> bool {
    LABELS[1..].iter().any(|name| has_label(row, name))
}

pub(super) fn project(db: &Connection, id: i64) -> Result<&'static str> {
    let (state, complete): (String, bool) = db.query_row(
        "SELECT state,COALESCE((SELECT complete FROM mission_rounds WHERE mission=missions.id
         AND published=1 AND success=1 ORDER BY attempt DESC LIMIT 1),0)
         FROM missions WHERE id=?",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(match state.as_str() {
        "queued" => "agent:ready",
        "running" => "agent:working",
        "paused" => "agent:paused",
        "blocked" => "agent:blocked",
        "stopped" => "agent:stopped",
        "done" if complete => "agent:done",
        "done" => "agent:review",
        _ => bail!("unknown mission state"),
    })
}

fn transition(db: &Connection, id: i64, command: &str) -> Result<()> {
    let (state, round, target): (String, i64, i64) = db.query_row(
        "SELECT state,round,target FROM missions WHERE id=?",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let (next, goal) = match (command, state.as_str()) {
        ("/pause", "running" | "queued") => ("paused", target),
        ("/resume", "paused") | ("/retry", "blocked") => ("queued", target.max(round + 1)),
        ("/stop", "running" | "queued" | "blocked" | "paused") => ("stopped", target),
        ("/stop", "done") if project(db, id)? == "agent:review" => ("stopped", target),
        (cmd, "done") => {
            let rounds = if cmd == "/continue" {
                1
            } else {
                let Some(n) = cmd
                    .strip_prefix("/continue ")
                    .and_then(|v| v.parse::<u32>().ok())
                    .filter(|n| (1..=20).contains(n))
                else {
                    return Ok(());
                };
                i64::from(n)
            };
            ("queued", round + rounds)
        }
        _ => return Ok(()),
    };
    db.execute(
        "UPDATE missions SET state=?, target=?,revision=revision+1,updated=? WHERE id=?",
        params![next, goal, now(), id],
    )?;
    Ok(())
}

impl Control<'_> {
    fn reconcile(&self, db: &mut Connection, viewer: u64, id: i64, row: &Value) -> Result<()> {
        let n = issue_number(row)?;
        ensure!(trusted(&row["user"], viewer), "untrusted control issue");
        let (key, goal): (String, String) = db.query_row(
            "SELECT creation_key,goal FROM missions WHERE id=? AND issue=?",
            params![id, n],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if key.starts_with(crate::supervisor::messages::ISSUE_REQUEST)
            || (key.starts_with("tg-") && body(row)?.starts_with("<!-- ctoloop-control:"))
        {
            ensure!(
                matches_marker(row, viewer, &marker(&key)?)?,
                "issue binding changed"
            );
        }
        if row["state"] == "closed" {
            transition(db, id, "/stop")?;
        } else {
            ensure!(row["state"] == "open", "invalid issue state");
            let mut withdrawn = false;
            if key.starts_with("github-") {
                let mut original = row.clone();
                if already_managed(row) {
                    original["labels"] = json!([{"name":"agent:ready"}]);
                }
                withdrawn = submission(&original, viewer)?.is_none_or(|(_, g)| g != goal);
                if withdrawn {
                    transition(db, id, "/pause")?;
                }
            }
            self.commands(db, viewer, id, n, row, withdrawn)?;
        }
        let label = project(db, id)?;
        if !has_label(row, label) {
            let labels = self.issues(&format!("/{n}/labels"), Some(json!({"labels":[label]})))?;
            ensure!(
                array(&labels)?.iter().any(|l| l["name"] == label),
                "status label not applied"
            );
        }
        // Never replace the complete label set: preserve unrelated user labels.
        for old in LABELS {
            if old != label && has_label(row, old) {
                self.request(
                    &[
                        "api",
                        &format!("repos/{REPOSITORY}/issues/{n}/labels/{old}"),
                        "--method",
                        "DELETE",
                    ],
                    None,
                )?;
            }
        }
        Ok(())
    }

    fn commands(
        &self,
        db: &mut Connection,
        viewer: u64,
        id: i64,
        n: i64,
        row: &Value,
        withdrawn: bool,
    ) -> Result<()> {
        let count = row["comments"].as_u64().context("missing comment count")?;
        ensure!(count <= 10_000, "too many control comments");
        let updated = row["updated_at"].as_str().unwrap_or("");
        let cursor:Option<(i64,i64,String)>=db.query_row(
            "SELECT last_comment,comment_count,updated_at FROM mission_issue_cursor WHERE mission=?",
            [id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        if cursor
            .as_ref()
            .is_some_and(|(_, c, u)| *c == count as i64 && updated == u && !updated.is_empty())
        {
            return Ok(());
        }
        let mut high = cursor.as_ref().map_or(0, |v| v.0);
        let mut commands = BTreeMap::new();
        for page in (1..=count.div_ceil(PAGE_SIZE)).rev() {
            let rows = self.comments(n, page)?;
            let mut caught_up = false;
            for comment in array(&rows)? {
                let cid = comment["id"]
                    .as_i64()
                    .filter(|v| *v > 0)
                    .context("missing comment id")?;
                if cursor.as_ref().is_some_and(|v| cid <= v.0) {
                    caught_up = true;
                    continue;
                }
                high = high.max(cid);
                if trusted(&comment["user"], viewer)
                    && comment["created_at"].is_string()
                    && comment["created_at"] == comment["updated_at"]
                {
                    let cmd = body(comment)?.trim();
                    // Historical commands must not wake old or restored tasks.
                    if (cursor.is_some() && !withdrawn) || matches!(cmd, "/pause" | "/stop") {
                        commands.insert(cid, cmd.to_owned());
                    }
                }
            }
            if caught_up {
                break;
            }
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for cmd in commands.values() {
            transition(&tx, id, cmd)?;
        }
        tx.execute(
            "INSERT INTO mission_issue_cursor(mission,last_comment,comment_count,updated_at)
            VALUES(?,?,?,?) ON CONFLICT(mission) DO UPDATE SET last_comment=excluded.last_comment,
            comment_count=excluded.comment_count,updated_at=excluded.updated_at",
            params![id, high, count as i64, updated],
        )?;
        tx.commit()?;
        Ok(())
    }
}

pub(in crate::supervisor) fn sync(s: &Service, issue: i64, id: i64) -> Result<()> {
    let client = Control::checked(&s.cfg)?;
    let row = client.issue(issue)?;
    let mut db = s.db.conn()?;
    let result = client.reconcile(&mut db, client.viewer()?, id, &row);
    if s.cfg.supervisor.issue_notifications() {
        let (bot, owner) =
            db.query_row("SELECT bot,owner FROM missions WHERE id=?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        super::notifications::observe(&tx, bot, owner, &row, true)?;
        tx.commit()?;
    }
    result
}

impl Inbox {
    pub(in crate::supervisor) fn reconcile(&self, s: &Service, bot: i64, owner: i64) -> Result<()> {
        let client = Control {
            gh: &s.cfg.repositories[0].github.gh_executable,
        };
        let mut db = s.db.conn()?;
        let entries = db
            .prepare(
                "SELECT id,issue,state FROM missions WHERE bot=? AND owner=? AND issue IS NOT NULL",
            )?
            .query_map(params![bot, owner], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, n, state) in entries {
            let result = if let Some(row) = self.rows.get(&n) {
                client.reconcile(&mut db, self.viewer, id, row)
            } else if matches!(state.as_str(), "queued" | "running" | "paused" | "blocked") {
                client
                    .issue(n)
                    .and_then(|row| client.reconcile(&mut db, self.viewer, id, &row))
            } else {
                continue;
            };
            if let Err(err) = result {
                eprintln!("PERFIT-DEV #{n} status: {err}");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn running_commands_invalidate_workers_and_done_requires_a_successful_handoff() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("../schema.sql"))?;
        db.execute(
            "INSERT INTO missions(id,bot,owner,issue,goal,state,target,updated,creation_key)
            VALUES(1,1,1,1,'test','running',1,'now','github-1')",
            [],
        )?;
        transition(&db, 1, "/pause")?;
        assert_eq!(project(&db, 1)?, "agent:paused");
        assert_eq!(
            db.query_row("SELECT revision FROM missions", [], |r| r.get::<_, i64>(0))?,
            1
        );
        transition(&db, 1, "/resume")?;
        assert_eq!(project(&db, 1)?, "agent:ready");
        db.execute("UPDATE missions SET state='done',round=1", [])?;
        assert_eq!(project(&db, 1)?, "agent:review");
        db.execute(
            "INSERT INTO mission_rounds VALUES(1,1,1,'verified',1,1,1)",
            [],
        )?;
        assert_eq!(project(&db, 1)?, "agent:done");
        transition(&db, 1, "/continue 21")?;
        assert_eq!(project(&db, 1)?, "agent:done");
        Ok(())
    }
}
