//! CTOLoop's host for the PERFITRSI repair policy.
mod adapter;
mod driver;
mod signing;
pub use adapter::{dispatch, stage_panel, status};
pub(crate) use driver::ManagedWorker;
pub use driver::{advance, monitor};

use crate::{
    config::{Config, Repo},
    db::{pause, Db},
    process::hash,
};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const PROFILE: &str = "ctoloop-repair/v1";
pub(crate) const HOST_TOKEN_ENV: &str = "CTOLOOP_RSI_HOST_TOKEN";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub tenant: String,
    pub project: String,
    pub worker: Option<WorkerConfig>,
    pub signing: Option<signing::Signing>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerConfig {
    pub engine: String,
    pub database: String,
    #[serde(default = "default_host_token_env")]
    pub host_token_env: String,
    #[serde(default = "default_interval")]
    pub interval_seconds: u64,
}

fn default_host_token_env() -> String {
    HOST_TOKEN_ENV.into()
}

fn default_interval() -> u64 {
    5
}

pub(crate) fn is_host_token_env(name: &str) -> bool {
    name == HOST_TOKEN_ENV
        || name
            .strip_prefix(HOST_TOKEN_ENV)
            .and_then(|suffix| suffix.strip_prefix('_'))
            .is_some_and(|suffix| {
                !suffix.is_empty()
                    && suffix
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            })
}

impl Scope {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            identifier(&self.tenant) && identifier(&self.project),
            "invalid PERFITRSI tenant or project"
        );
        if let Some(worker) = &self.worker {
            ensure!(
                !worker.engine.is_empty() && !worker.database.is_empty(),
                "PERFITRSI worker requires engine and database paths"
            );
            ensure!(
                is_host_token_env(&worker.host_token_env),
                "PERFITRSI host token environment name must use the {HOST_TOKEN_ENV} prefix"
            );
            ensure!(
                (1..30).contains(&worker.interval_seconds),
                "PERFITRSI worker interval must be within the 30-second observation grace period"
            );
        }
        if let Some(signing) = &self.signing {
            signing.validate()?;
        }
        Ok(())
    }

    fn identity(&self) -> Result<String> {
        #[derive(Serialize)]
        struct Identity<'a> {
            tenant: &'a str,
            project: &'a str,
        }
        Ok(serde_json::to_string(&Identity {
            tenant: &self.tenant,
            project: &self.project,
        })?)
    }

    fn command(&self, op: &str) -> Value {
        json!({"op":op,"tenant":self.tenant,"project":self.project,"profile":PROFILE})
    }
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn scope(repo: &Repo) -> Result<&Scope> {
    repo.rsi
        .as_ref()
        .context("configure repositories.rsi first")
}

fn seconds() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    max_iterations: u64,
    replan_after_stalls: u64,
}

impl Policy {
    fn validate(&self) -> Result<()> {
        ensure!(
            (2..=8).contains(&self.max_iterations)
                && (1..self.max_iterations).contains(&self.replan_after_stalls),
            "PERFITRSI patch must allow a distinct replan within two to eight rounds"
        );
        Ok(())
    }
}

struct Binding {
    epoch: String,
    active: String,
    canary: Option<String>,
    percent: i64,
    expires: i64,
    round: i64,
}

fn binding(db: &Connection, repo: &Repo) -> Result<Binding> {
    let expected = scope(repo)?.identity()?;
    db.query_row(
        "SELECT epoch,active,canary,percent,expires,round FROM rsi_binding
         WHERE repository=? AND scope=?",
        params![repo.repository, expected],
        |row| {
            Ok(Binding {
                epoch: row.get(0)?,
                active: row.get(1)?,
                canary: row.get(2)?,
                percent: row.get(3)?,
                expires: row.get(4)?,
                round: row.get(5)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| pause("PERFITRSI host binding is missing or scope changed"))
}

pub fn initialize(
    db: &Db,
    repo: &Repo,
    cfg: &Config,
    baseline: &str,
    epoch: &str,
) -> Result<Value> {
    ensure!(
        identifier(baseline) && identifier(epoch),
        "invalid PERFITRSI baseline or epoch"
    );
    let scope = scope(repo)?;
    let workflow = &cfg.workflow;
    let policy = Policy {
        max_iterations: workflow
            .max_iterations
            .min(workflow.looper.pause_after_stalls),
        replan_after_stalls: workflow.looper.replan_after_stalls,
    };
    policy.validate()?;
    let mut connection = db.conn()?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let inserted = tx.execute(
        "INSERT OR IGNORE INTO rsi_binding(repository,scope,epoch,active) VALUES(?,?,?,?)",
        params![repo.repository, scope.identity()?, epoch, baseline],
    )?;
    if inserted == 1 {
        tx.execute(
            "INSERT INTO rsi_versions(repository,version,policy) VALUES(?,?,?)",
            params![repo.repository, baseline, serde_json::to_string(&policy)?],
        )?;
    }
    let bound = binding(&tx, repo)?;
    ensure!(
        bound.epoch == epoch && bound.active == baseline && bound.canary.is_none(),
        "PERFITRSI host already has a different or in-flight binding"
    );
    tx.commit()?;
    let mut bind = scope.command("bind");
    bind["epoch"] = json!(epoch);
    bind["active"] = json!(baseline);
    bind["simulated"] = json!(false);
    bind["canary"] = Value::Null;
    Ok(bind)
}

pub(crate) struct Route {
    version: String,
    round: Option<i64>,
    policy: Policy,
}

impl Route {
    pub(crate) fn configure(&self, cfg: &mut Config) {
        let w = &mut cfg.workflow;
        w.max_iterations = self.policy.max_iterations;
        w.looper.enabled = true;
        w.looper.replan_after_stalls = self.policy.replan_after_stalls;
        w.looper.pause_after_stalls = self.policy.max_iterations;
        w.looper.require_new_evidence = true;
        w.looper.prevent_repeated_strategy = true;
        w.knowledge.enabled = false;
        if self.round.is_some() {
            cfg.automation.create_draft_pr = true;
        }
    }
}

fn saved_route(db: &Connection, repo: &Repo, run: i64) -> Result<Option<Route>> {
    let raw: Option<(String, Option<i64>, String)> = db
        .query_row(
            "SELECT version,round,policy FROM rsi_routes WHERE repository=? AND run_id=?",
            params![repo.repository, run],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    raw.map(|(version, round, policy)| {
        Ok(Route {
            version,
            round,
            policy: serde_json::from_str(&policy)?,
        })
    })
    .transpose()
}

fn check_canary(bound: &Binding, route: &Route) -> Result<()> {
    if let Some(round) = route.round {
        if bound.active != route.version
            && (bound.canary.as_deref() != Some(route.version.as_str())
                || bound.round != round
                || seconds() >= bound.expires)
        {
            return Err(pause("PERFITRSI canary expired or was rolled back"));
        }
    }
    Ok(())
}

pub(crate) fn route(
    db: &Db,
    repo: &Repo,
    run: i64,
    issue: i64,
    legacy_checkpoint: bool,
) -> Result<Option<Route>> {
    let mut connection = db.conn()?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(pinned) = saved_route(&tx, repo, run)? {
        binding(&tx, repo)?;
        return Ok(Some(pinned));
    }
    if legacy_checkpoint {
        return Ok(None);
    }
    let bound = binding(&tx, repo)?;
    let key = hash(format!("{}/{}/{issue}", repo.repository, bound.epoch));
    let bucket = (u64::from_str_radix(&key[..16], 16)? % 100) as i64;
    let now = seconds();
    let canary = bound
        .canary
        .as_deref()
        .filter(|_| now < bound.expires && bucket < bound.percent);
    let version = canary.unwrap_or(&bound.active);
    let round = canary.map(|_| bound.round);
    let raw: String = tx.query_row(
        "SELECT policy FROM rsi_versions WHERE repository=? AND version=?",
        params![repo.repository, version],
        |row| row.get(0),
    )?;
    let policy: Policy = serde_json::from_str(&raw)?;
    policy.validate()?;
    tx.execute(
        "INSERT INTO rsi_routes(run_id,repository,issue,version,round,started,policy)
         VALUES(?,?,?,?,?,?,?)",
        params![run, repo.repository, issue, version, round, now, raw],
    )?;
    tx.commit()?;
    Ok(Some(Route {
        version: version.into(),
        round,
        policy,
    }))
}

pub(crate) fn check_route(db: &Db, repo: &Repo, run: i64) -> Result<()> {
    if repo.rsi.is_some() {
        let conn = db.conn()?;
        if let Some(route) = saved_route(&conn, repo, run)? {
            check_canary(&binding(&conn, repo)?, &route)?;
        }
    }
    Ok(())
}

/// Only export typed fields. Logs, credentials, prompts, repository contents
/// and the human-readable failure detail stay on the delivery host.
pub fn learning_event(db: &Db, repo: &Repo, run: i64) -> Result<Value> {
    let mut conn = db.conn()?;
    let tx = conn.transaction()?;
    let bound = binding(&tx, repo)?;
    let scope = scope(repo)?;
    let (issue, version, started, raw, stalled): (i64, String, i64, String, bool) = tx
        .query_row(
            "SELECT p.issue,p.version,p.started,p.policy,r.status='needs_input'
         FROM rsi_routes p JOIN runs r ON r.id=p.run_id AND r.repository=p.repository
         AND r.issue_number=p.issue WHERE p.repository=? AND p.run_id=? AND p.round IS NULL
         AND (r.status='failed' OR (r.status='needs_input' AND r.detail LIKE '%stopped after %'))",
            params![repo.repository, run],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .context("expected a failed non-canary delivery in the selected repository")?;
    let policy: Policy = serde_json::from_str(&raw)?;
    policy.validate()?;
    let saved: String = tx.query_row(
        "SELECT policy FROM rsi_versions WHERE repository=? AND version=?",
        params![repo.repository, version],
        |r| r.get(0),
    )?;
    ensure!(
        policy == serde_json::from_str::<Policy>(&saved)?,
        "run policy does not match host version"
    );
    Ok(
        json!({"schema":"ctoloop.learning/v1", "repository":repo.repository,
        "tenant":scope.tenant,"project":scope.project,"profile":PROFILE,"epoch":bound.epoch,
        "run_id":run,"issue":issue,"started":started,"version":version,"policy":policy,
        "failure_type":if stalled {"repair_stalled"} else {"workflow_step_error"}}),
    )
}

pub fn learning_queue(db: &Db, repo: &Repo, after: i64) -> Result<Value> {
    ensure!(after >= 0, "invalid learning cursor");
    let conn = db.conn()?;
    let scope = scope(repo)?;
    binding(&conn, repo)?;
    let mut stmt=conn.prepare(
        "SELECT p.run_id FROM rsi_routes p JOIN runs r ON r.id=p.run_id AND r.repository=p.repository
         AND r.issue_number=p.issue JOIN rsi_binding b ON b.repository=p.repository AND p.version=b.active
         WHERE p.repository=? AND p.run_id>? AND p.round IS NULL AND
         (r.status='failed' OR (r.status='needs_input' AND r.detail LIKE '%stopped after %'))
         ORDER BY p.run_id LIMIT 50")?;
    let ids = stmt
        .query_map(params![repo.repository, after], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"tenant":scope.tenant,"project":scope.project,"runs":ids}))
}
