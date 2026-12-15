use crate::db::{now, when, Db};
use anyhow::{ensure, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior::Immediate};
use serde_json::{json, Value as V};

#[derive(Clone)]
pub struct Job {
    pub db: Db,
    pub key: String,
    pub repo: String,
    pub issue: i64,
    pub kind: String,
    pub data: V,
    owner: String,
    pub(crate) iteration: i64,
    watermark: i64,
}
pub enum Outcome {
    Done(String),
    Watch(String, String, String),
    Stopped(String),
}
impl Db {
    pub fn enqueue(
        &self,
        key: &str,
        repo: &str,
        issue: i64,
        kind: &str,
        data: V,
        restart: bool,
    ) -> Result<bool> {
        let t = now();
        Ok(self.conn()?.execute(
            "INSERT INTO durable_workflows(id, repository, issue_number, kind, state,
                 status, payload, next_wake_at, deadline_at, created_at, updated_at,
                 progress_at)
             VALUES(?1, ?2, ?3, ?4, 'queued', 'pending', ?5, ?6, ?7, ?6, ?6, ?6)
             ON CONFLICT(id) DO UPDATE
             SET status='pending', state='queued',
                 payload=CASE WHEN kind='issue-delivery' AND status='failed' AND
                     (state='interrupted' OR last_error IN
                         ('expired lease or stalled worker', 'workflow deadline exceeded'))
                     THEN json_remove(payload, '$._execution_failures') ELSE ?5 END,
                 updated_at=?6,
                 next_wake_at=?6, deadline_at=?7, progress_at=?6, progress_key='',
                 last_error='', result='', recovery_attempts=0
             WHERE ?8 AND status IN ('failed', 'needs_input', 'cancelled', 'completed') AND
                 kind=?4 AND repository=?2 AND issue_number=?3",
            params![
                key,
                repo,
                issue,
                kind,
                data,
                t,
                when(self.rt.max_wait_hours as i64 * 3600),
                restart
            ],
        )? == 1)
    }
    pub fn retry_issue(&self, key: &str, iteration: i64) -> Result<bool> {
        let t = now();
        Ok(self.conn()?.execute(
            "UPDATE durable_workflows
             SET status='pending', state='queued',
                 payload=json_remove(payload, '$._execution_failures'),
                 updated_at=?1, next_wake_at=?1, deadline_at=?2, progress_at=?1,
                 progress_key='', last_error='', result='', recovery_attempts=0
             WHERE id=?3 AND iteration=?4 AND kind='issue-delivery'
                 AND status IN ('failed', 'needs_input')",
            params![
                t,
                when(self.rt.max_wait_hours as i64 * 3600),
                key,
                iteration
            ],
        )? == 1)
    }
    // Recover lost leases and reserve one due job under the same write lock.
    // PR reads can overlap writes. Production updates stay ordered per repository.
    pub fn acquire(&self) -> Result<Option<Job>> {
        let mut c = self.conn()?;
        let tx = c.transaction_with_behavior(Immediate)?;
        let t = now();
        tx.execute(
            "UPDATE workflow_attempts
             SET status='abandoned', finished_at=?1, detail='expired lease or stalled worker'
             WHERE status='running' AND workflow_id IN (
             SELECT id
             FROM durable_workflows
             WHERE status='running' AND (lease_expires_at<=?1 OR progress_at<=?2 OR
                 deadline_at<=?1))",
            params![t, when(-(self.rt.stalled_after_seconds as i64))],
        )?;
        tx.execute(
            "UPDATE durable_workflows
             SET status='failed', last_error='workflow deadline exceeded', updated_at=?1
             WHERE status IN ('waiting', 'pending') AND deadline_at<=?1",
            [&t],
        )?;
        tx.execute(
            "UPDATE durable_workflows
             SET status=CASE WHEN recovery_attempts>=?3 OR deadline_at<=?1
                     THEN 'failed' ELSE 'pending' END,
                 recovery_attempts=recovery_attempts+1, lease_owner=NULL,
                 lease_expires_at=NULL, heartbeat_at=NULL, next_wake_at=?1, updated_at=?1,
                 last_error=CASE WHEN deadline_at<=?1 THEN 'workflow deadline exceeded'
                     ELSE 'expired lease or stalled worker' END
             WHERE status='running' AND (lease_expires_at<=?1 OR progress_at<=?2 OR
                 deadline_at<=?1)",
            params![
                t,
                when(-(self.rt.stalled_after_seconds as i64)),
                i64::try_from(self.rt.max_recovery_attempts)?
            ],
        )?;
        tx.execute(
            "UPDATE durable_workflows
             SET state='interrupted'
             WHERE kind='issue-delivery' AND status='failed' AND state!='interrupted'
                 AND last_error IN ('expired lease or stalled worker', 'workflow deadline exceeded')",
            [],
        )?;
        tx.execute(
            "UPDATE runs SET status='failed', detail=job.last_error, updated_at=?1
             FROM durable_workflows job
             WHERE job.kind='issue-delivery' AND job.status='failed' AND job.state='interrupted'
                 AND runs.status='running' AND runs.repository=job.repository
                 AND runs.issue_number=job.issue_number
                 AND runs.id=json_extract(job.payload, '$.run_id')",
            [&t],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO durable_workflows(id, repository, issue_number, kind, state,
                 status, payload, next_wake_at, deadline_at, created_at, updated_at, progress_at)
             SELECT 'cleanup:' || id || ':' || iteration, repository, issue_number, 'issue-cleanup',
                 'queued', 'pending', json_object('job_id', id, 'iteration', iteration,
                     'run_id', json_extract(payload, '$.run_id')), ?1, ?2, ?1, ?1, ?1
             FROM durable_workflows
             WHERE kind='issue-delivery' AND status='failed' AND state='interrupted'
                 AND json_extract(payload, '$.run_id')>0",
            params![t, when(self.rt.max_wait_hours as i64 * 3600)],
        )?;
        tx.execute(
            "UPDATE workflow_watches
             SET active=0
             WHERE active=1 AND workflow_id IN (
             SELECT id
             FROM durable_workflows
             WHERE status IN ('failed', 'cancelled', 'needs_input', 'completed'))",
            [],
        )?;
        let owner = format!("rust-{}-{}", std::process::id(), rand::random::<u64>());
        let job = tx
            .query_row(
                "SELECT j.id, j.repository, coalesce(j.issue_number, 0), j.kind, j.payload,
                 j.iteration+1, coalesce((
             SELECT max(id)
             FROM workflow_events
             WHERE workflow_id=j.id), 0)
             FROM durable_workflows j
             WHERE j.status='pending' AND j.next_wake_at<=?1
             AND (j.kind='pr-lifecycle' OR NOT EXISTS (
             SELECT 1
             FROM durable_workflows a
             WHERE a.repository=j.repository AND a.kind!='pr-lifecycle' AND
                 (a.status='running' OR (a.status='pending' AND j.kind='production-update'
                 AND a.kind='production-update' AND a.rowid<j.rowid))))
             ORDER BY j.next_wake_at, j.rowid LIMIT 1",
                [&t],
                |r| {
                    Ok(Job {
                        db: self.clone(),
                        key: r.get(0)?,
                        repo: r.get(1)?,
                        issue: r.get(2)?,
                        kind: r.get(3)?,
                        data: r.get(4)?,
                        owner,
                        iteration: r.get(5)?,
                        watermark: r.get(6)?,
                    })
                },
            )
            .optional()?;
        if let Some(j) = &job {
            tx.execute(
                "UPDATE durable_workflows
             SET status='running', lease_owner=?1, iteration=?2, lease_expires_at=?3,
                 heartbeat_at=?4, progress_at=?4, updated_at=?4
             WHERE id=?5",
                params![
                    j.owner,
                    j.iteration,
                    when(self.rt.lease_seconds as i64),
                    t,
                    j.key
                ],
            )?;
            tx.execute(
                "INSERT INTO workflow_attempts(workflow_id, iteration, owner, state, status,
                 started_at, heartbeat_at, progress_key)
             SELECT id, iteration, lease_owner, state, status, updated_at, heartbeat_at,
                 progress_key
             FROM durable_workflows
             WHERE id=?",
                [&j.key],
            )?;
        }
        tx.commit()?;
        Ok(job)
    }
    pub fn notify(&self, id: &str, key: &str, kind: &str, resource: &str, data: V) -> Result<bool> {
        ensure!(data.is_object() && !key.is_empty(), "invalid event");
        let mut c = self.conn()?;
        let tx = c.transaction_with_behavior(Immediate)?;
        let t = now();
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO workflow_events(event_key, workflow_id, event_type,
                 resource_id, payload, created_at)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6
             WHERE EXISTS(
             SELECT 1
             FROM workflow_watches
             WHERE workflow_id=?2 AND event_type=?3 AND resource_id=?4 AND active=1)",
            params![format!("{key}:{id}"), id, kind, resource, data, t],
        )?;
        if inserted > 0 {
            tx.execute(
                "UPDATE workflow_watches
             SET active=0, updated_at=?
             WHERE workflow_id=? AND event_type=? AND resource_id=?",
                params![t, id, kind, resource],
            )?;
            tx.execute(
                "UPDATE durable_workflows
             SET status='pending', next_wake_at=?1, updated_at=?1
             WHERE id=?2 AND status='waiting'",
                params![t, id],
            )?;
        }
        tx.commit()?;
        Ok(inserted > 0)
    }
}
impl Job {
    pub fn start_run(&self, branch: &str) -> Result<i64> {
        let mut c = self.db.conn()?;
        let tx = c.transaction_with_behavior(Immediate)?;
        let id = Db::insert_run(&tx, &self.repo, self.issue, branch)?;
        let changed = tx.execute(
            "UPDATE durable_workflows SET payload=json_patch(payload, ?1)
             WHERE id=?2 AND status='running' AND lease_owner=?3 AND iteration=?4
                 AND lease_expires_at>?5 AND (deadline_at IS NULL OR deadline_at>?5)
                 AND coalesce(json_extract(payload, '$.run_id'), 0)=0",
            params![
                json!({"run_id":id,"branch":branch}),
                self.key,
                self.owner,
                self.iteration,
                now()
            ],
        )?;
        ensure!(changed == 1, "lease lost or run already attached");
        tx.commit()?;
        Ok(id)
    }
    pub fn heartbeat(&self) -> Result<()> {
        self.save("", json!({}))
    }
    pub fn save(&self, step: &str, changes: V) -> Result<()> {
        let mut c = self.db.conn()?;
        let tx = c.transaction_with_behavior(Immediate)?;
        let t = now();
        let updated = tx.execute(
            "UPDATE durable_workflows
             SET heartbeat_at=?1, updated_at=?1, lease_expires_at=?2,
                 payload=json_patch(payload, ?3), state=CASE WHEN ?4='' THEN state ELSE ?4
                 END, progress_at=CASE WHEN ?4!='' AND ?4!=progress_key THEN ?1 ELSE
                 progress_at END, progress_key=CASE WHEN ?4='' THEN progress_key ELSE ?4 END
             WHERE id=?5 AND status='running' AND lease_owner=?6 AND iteration=?7 AND
                 lease_expires_at>?1 AND (deadline_at IS NULL OR deadline_at>?1)",
            params![
                t,
                when(self.db.rt.lease_seconds as i64),
                changes,
                step,
                self.key,
                self.owner,
                self.iteration
            ],
        )?;
        ensure!(updated == 1, "lease lost");
        tx.execute(
            "UPDATE workflow_attempts
             SET heartbeat_at=?1, progress_key=CASE WHEN ?2='' THEN progress_key ELSE ?2 END
             WHERE workflow_id=?3 AND iteration=?4 AND owner=?5",
            params![t, step, self.key, self.iteration, self.owner],
        )?;
        tx.commit()?;
        Ok(())
    }
    // Consume only the events visible when this attempt was acquired. Newer
    // events must wake a worker again, even if it just requested a watch.
    pub fn apply(&self, result: Result<Outcome>) -> Result<()> {
        let mut c = self.db.conn()?;
        let tx = c.transaction_with_behavior(Immediate)?;
        let t = now();
        let mut error = String::new();
        let mut watch = None;
        let mut delay = 0;
        let mut payload = json!({});
        let (status, state) = match result {
            Ok(Outcome::Done(s)) => ("completed", s),
            Ok(Outcome::Stopped(s)) => ("failed", s),
            Ok(Outcome::Watch(state, resource, observation)) => {
                payload = serde_json::from_str(&observation)?;
                watch = Some((resource, observation));
                ("waiting", state)
            }
            Err(e) => {
                error = format!("{e:#}");
                let failures = self.data["_execution_failures"].as_u64().unwrap_or(0) + 1;
                if crate::db::paused(&e) {
                    ("needs_input", "needs_input".into())
                } else if failures >= self.db.rt.max_execution_attempts {
                    ("failed", "failed".into())
                } else {
                    payload = json!({"_execution_failures":failures});
                    delay = self.db.rt.retry_backoff_seconds as i64;
                    ("pending", String::new())
                }
            }
        };
        let changed = tx.execute(
            "UPDATE durable_workflows
             SET status=?1, state=CASE WHEN ?2='' THEN state ELSE ?2 END,
                 payload=json_patch(payload, ?3), next_wake_at=?4, last_error=?5,
                 updated_at=?6, lease_owner=NULL, lease_expires_at=NULL, heartbeat_at=NULL,
                 result=CASE WHEN ?1='completed' THEN ?2 ELSE '' END
             WHERE id=?7 AND status='running' AND lease_owner=?8 AND iteration=?9 AND
                 lease_expires_at>?6 AND (deadline_at IS NULL OR deadline_at>?6)",
            params![
                status,
                state,
                payload,
                when(delay),
                error,
                t,
                self.key,
                self.owner,
                self.iteration
            ],
        )?;
        ensure!(changed == 1, "lease lost before transition");
        tx.execute(
            "UPDATE workflow_attempts
             SET status=?, finished_at=?, detail=?
             WHERE workflow_id=? AND iteration=? AND owner=?",
            params![status, t, error, self.key, self.iteration, self.owner],
        )?;
        if status != "pending" {
            tx.execute(
                "UPDATE workflow_events
             SET processed_at=?
             WHERE workflow_id=? AND id<=? AND processed_at IS NULL",
                params![t, self.key, self.watermark],
            )?;
            tx.execute(
                "UPDATE workflow_watches SET active=0 WHERE workflow_id=?",
                [&self.key],
            )?;
        }
        if let Some((resource, observation)) = watch {
            tx.execute(
                "INSERT INTO workflow_watches(workflow_id, event_type, resource_id,
                 last_observation, next_check_at, active, created_at, updated_at)
             VALUES(?1, 'github-pr', ?2, ?3, ?4, 1, ?5, ?5)",
                params![
                    self.key,
                    resource,
                    observation,
                    when(self.db.rt.poll_fallback_seconds as i64),
                    t
                ],
            )?;
            tx.execute(
                "UPDATE durable_workflows
             SET status='pending'
             WHERE id=?1 AND EXISTS(
             SELECT 1
             FROM workflow_events
             WHERE workflow_id=?1 AND processed_at IS NULL)",
                [&self.key],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
