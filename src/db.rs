use crate::config::{Budget, Runtime};
use anyhow::{ensure, Context, Result};
use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value as V};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub fn when(offset: i64) -> String {
    (Utc::now() + chrono::Duration::seconds(offset)).to_rfc3339_opts(SecondsFormat::Micros, false)
}
pub fn now() -> String {
    when(0)
}
pub fn pause(reason: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!("needs_input: {reason}")
}
pub fn paused(err: &anyhow::Error) -> bool {
    err.chain()
        .any(|x| x.to_string().starts_with("needs_input:"))
}

#[derive(Clone)]
pub struct Db {
    pub path: PathBuf,
    pub rt: Runtime,
}
impl Db {
    pub fn open(root: &Path, rt: Runtime) -> Result<Self> {
        let path = root.join("state/runs.sqlite3");
        std::fs::create_dir_all(path.parent().unwrap())?;
        let db = Self { path, rt };
        let mut c = db.conn()?;
        c.execute_batch("PRAGMA journal_mode=WAL;")?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(include_str!("schema.sql"))?;
        tx.execute_batch(include_str!("rsi/schema.sql"))?;
        if tx.query_row(
            "SELECT count(*) FROM pragma_table_info('runs') WHERE name='repository'",
            [],
            |r| r.get::<_, i64>(0),
        )? == 0
        {
            tx.execute(
                "ALTER TABLE runs ADD COLUMN repository TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }
        tx.commit()?;
        Ok(db)
    }
    pub fn conn(&self) -> Result<Connection> {
        let c = Connection::open(&self.path)?;
        c.busy_timeout(Duration::from_secs(10))?;
        c.execute_batch("PRAGMA foreign_keys=ON;")?;
        Ok(c)
    }
    pub fn start(&self, repo: &str, issue: i64, branch: &str) -> Result<i64> {
        let c = self.conn()?;
        Self::insert_run(&c, repo, issue, branch)
    }
    pub(crate) fn insert_run(c: &Connection, repo: &str, issue: i64, branch: &str) -> Result<i64> {
        c.execute(
            "INSERT INTO runs(repository, issue_number, branch, status, created_at,
                 updated_at)
             VALUES(?, ?, ?, 'running', ?4, ?4)",
            params![repo, issue, branch, now()],
        )?;
        Ok(c.last_insert_rowid())
    }
    pub fn finish(&self, id: i64, status: &str, detail: &str) -> Result<()> {
        self.conn()?.execute(
            "UPDATE runs
             SET status=?, detail=?, updated_at=?
             WHERE id=? AND status NOT IN ('production-updated', 'pr-closed', 'pr-merged')",
            params![status, detail, now(), id],
        )?;
        Ok(())
    }
    pub fn decision(
        &self,
        id: i64,
        phase: &str,
        description: &str,
        reason: &str,
        result: &str,
    ) -> Result<()> {
        self.conn()?.execute(
            "INSERT INTO run_decisions(run_id, phase, decision, reason, evidence, result,
                 created_at)
             VALUES(?, ?, ?, ?, '', ?, ?)",
            params![id, phase, description, reason, result, now()],
        )?;
        Ok(())
    }
    pub fn record(&self, id: i64, item: &str, phase: &str, data: V) -> Result<()> {
        self.conn()?.execute(
            "INSERT INTO workflow_evidence(run_id,item,phase,data) VALUES(?,?,?,?)",
            params![id, item, phase, data],
        )?;
        Ok(())
    }
    pub fn entries(&self, id: i64) -> Result<Vec<V>> {
        let c = self.conn()?;
        let mut s = c.prepare(
            "SELECT item,phase,data,created_at FROM workflow_evidence WHERE run_id=? ORDER BY id",
        )?;
        let rows = s.query_map([id],|r|Ok(json!({"item":r.get::<_,String>(0)?,"phase":r.get::<_,String>(1)?,"data":r.get::<_,V>(2)?,"at":r.get::<_,String>(3)?})))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
    pub fn lessons(&self, repo: &str, playbook: &str, id: i64) -> Result<Vec<V>> {
        let c = self.conn()?;
        let mut s = c.prepare(
            "SELECT e.data, e.phase, e.run_id, e.item
             FROM workflow_evidence e JOIN runs r ON r.id=e.run_id
             WHERE r.repository=? AND r.id!=? AND e.phase IN ('accepted', 'rejected') AND
                 json_extract(e.data, '$.share')=1 AND json_extract(e.data, '$.version')=1
                 AND json_extract(e.data, '$.playbook')=?
             ORDER BY e.id DESC LIMIT 6",
        )?;
        let rows = s.query_map(params![repo,id,playbook],|r|Ok(json!({"data":r.get::<_,V>(0)?,"phase":r.get::<_,String>(1)?,"run":r.get::<_,i64>(2)?,"item":r.get::<_,String>(3)?})))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
    pub fn report(&self, id: i64) -> Result<V> {
        let spend = self
            .conn()?
            .query_row(
                "SELECT json_object('calls', calls, 'tokens', tokens, 'started', started,
                 'outstanding', outstanding)
             FROM workflow_spend
             WHERE run_id=?",
                [id],
                |r| r.get::<_, V>(0),
            )
            .optional()?
            .unwrap_or(json!({}));
        Ok(json!({"entries":self.entries(id)?,"spend":spend}))
    }
    pub fn history(&self, id: Option<i64>) -> Result<Vec<String>> {
        let c = self.conn()?;
        let mut s = c.prepare(if id.is_some() {
            "SELECT phase, decision, reason, evidence, result, created_at
             FROM run_decisions
             WHERE run_id=?
             ORDER BY id"
        } else {
            "SELECT repository, issue_number, branch, status, updated_at, detail, id
             FROM runs
             ORDER BY id DESC LIMIT 20"
        })?;
        let count = s.column_count();
        let mut rows = s.query(rusqlite::params_from_iter(id))?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            let mut fields = vec![];
            for i in 0..count {
                let v: V = r
                    .get(i)
                    .unwrap_or_else(|_| json!(r.get::<_, String>(i).unwrap_or_default()));
                fields.push(match v {
                    V::String(s) => s,
                    V::Null => String::new(),
                    _ => v.to_string(),
                })
            }
            out.push(fields.join("\t"));
        }
        Ok(out)
    }
    // A reservation is committed before dispatch so a second worker cannot overbook calls.
    pub fn budget(&self, id: i64, b: &Budget, reserve: bool) -> Result<u64> {
        let mut c = self.conn()?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let t = Utc::now().timestamp_millis() as f64 / 1000.;
        tx.execute(
            "INSERT OR IGNORE INTO workflow_spend(run_id,started) VALUES(?,?)",
            params![id, t],
        )?;
        let (calls, tokens, started, out): (i64, i64, f64, i64) = tx.query_row(
            "SELECT calls,tokens,started,outstanding FROM workflow_spend WHERE run_id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let (calls, tokens, out) = (
            u64::try_from(calls)?,
            u64::try_from(tokens)?,
            u64::try_from(out)?,
        );
        if reserve && b.max_agent_calls_per_issue > 0 && calls >= b.max_agent_calls_per_issue {
            return Err(pause("agent call budget exhausted"));
        }
        let cap = b.max_tokens_per_issue;
        if cap > 0 && (out > 0 || tokens > cap || (reserve && tokens == cap)) {
            return Err(pause("token budget exhausted or usage unaccounted"));
        }
        let remaining = if b.max_runtime_minutes == 0 {
            u64::MAX
        } else {
            (started + 60. * b.max_runtime_minutes as f64 - t).ceil() as u64
        };
        if remaining == 0 {
            return Err(pause("runtime budget exhausted"));
        }
        if reserve {
            tx.execute(
                "UPDATE workflow_spend SET calls=calls+1,outstanding=outstanding+1 WHERE run_id=?",
                [id],
            )?;
        }
        tx.commit()?;
        Ok(remaining)
    }
    pub fn account(&self, id: i64, tokens: u64) -> Result<()> {
        let tokens = i64::try_from(tokens).context("token count exceeds SQLite integer range")?;
        ensure!(
            self.conn()?.execute(
                "UPDATE workflow_spend
             SET tokens=tokens+?, outstanding=outstanding-1
             WHERE run_id=? AND outstanding>0",
                params![tokens, id]
            )? == 1,
            "missing reservation"
        );
        Ok(())
    }
    pub fn status(&self, key: &str) -> Result<V> {
        let c = self.conn()?;
        let mut s = c.prepare("SELECT * FROM durable_workflows WHERE id=?")?;
        let names: Vec<_> = s.column_names().map(str::to_owned).collect();
        let mut rows = s.query([key])?;
        let r = rows.next()?.context("unknown workflow")?;
        let mut v = json!({});
        for (i, n) in names.iter().enumerate() {
            v[n] = if n == "payload" {
                r.get(i)?
            } else if let Ok(k) = r.get::<_, i64>(i) {
                json!(k)
            } else {
                json!(r.get::<_, Option<String>>(i)?)
            };
        }
        Ok(v)
    }
}
