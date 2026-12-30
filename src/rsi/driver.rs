use super::{adapter, binding, scope, seconds, signing, WorkerConfig, PROFILE};
use crate::{
    config::Repo,
    db::Db,
    process::{run, Output},
};
use anyhow::{ensure, Context, Result};
use rusqlite::params;
use serde_json::{json, Value};
use std::{path::Path, process::Command};

struct Engine<'a> {
    binary: &'a Path,
    database: &'a Path,
    credential: &'a str,
}

impl Engine<'_> {
    fn command(&self) -> Command {
        let mut command = Command::new(self.binary);
        command
            .env("RSI_TOKEN", self.credential)
            .env_remove("RSI_HOST_TOKEN")
            .env_remove("RSI_REVIEW_TOKEN");
        command
    }

    fn runtime(&self, input: &Value) -> Result<Output> {
        run(
            self.command().arg("runtime").arg(self.database),
            &input.to_string(),
            30,
        )
    }

    fn request(&self, input: &Value) -> Result<Value> {
        Ok(serde_json::from_str(&self.runtime(input)?.checked()?)?)
    }

    fn check_version(&self) -> Result<()> {
        ensure!(
            self.binary.is_absolute() && self.binary.is_file(),
            "pass the absolute path to the native PERFITRSI binary"
        );
        ensure!(
            self.database.is_file(),
            "PERFITRSI runtime database is missing"
        );
        let version = run(
            self.command().env_remove("RSI_TOKEN").arg("--version"),
            "",
            10,
        )?
        .checked()?;
        ensure!(
            version == "rsi 0.13.0" || version == "rsi 0.15.0",
            "CTOLoop PERFITRSI host expects native rsi 0.13.0 or 0.15.0"
        );
        Ok(())
    }
}

pub(crate) struct ManagedWorker<'a> {
    settings: &'a WorkerConfig,
    credential: String,
}

impl<'a> ManagedWorker<'a> {
    pub(crate) fn connect(db: &Db, repo: &'a Repo) -> Result<Option<Self>> {
        let Some(settings) = repo.rsi.as_ref().and_then(|scope| scope.worker.as_ref()) else {
            return Ok(None);
        };
        let credential = std::env::var(&settings.host_token_env).with_context(|| {
            format!(
                "set {} to the PERFITRSI host credential",
                settings.host_token_env
            )
        })?;
        let worker = Self {
            settings,
            credential,
        };
        worker.check(db, repo)?;
        Ok(Some(worker))
    }

    fn engine(&self) -> Engine<'_> {
        Engine {
            binary: Path::new(&self.settings.engine),
            database: Path::new(&self.settings.database),
            credential: &self.credential,
        }
    }

    fn check(&self, db: &Db, repo: &Repo) -> Result<()> {
        let engine = self.engine();
        engine.check_version()?;
        let scope = scope(repo)?;
        let before = engine.request(&scope.command("status"))?;
        let state = &before["state"];
        signing::check_registration(scope, state)?;
        let conn = db.conn()?;
        let bound = binding(&conn, repo)?;
        let pending = &state["job"]["request"];
        let candidate = pending["candidate"]["version"].as_str();
        let canary_matches = state["confirmed"]["canary"] == json!(bound.canary);
        let same_baseline = state["baseline"] == bound.active;
        let recovering = match pending["action"].as_str() {
            Some("canary") => {
                same_baseline && candidate.is_some() && candidate == bound.canary.as_deref()
            }
            Some("rollback") => same_baseline && bound.canary.is_none(),
            Some("promote") => candidate == Some(bound.active.as_str()) && bound.canary.is_none(),
            _ => false,
        };
        ensure!(
            state["epoch"] == bound.epoch
                && state["simulated"] == false
                && ((same_baseline && canary_matches) || recovering),
            "PERFITRSI runtime and CTOLoop host bindings differ"
        );

        // The native runtime authenticates the role before validating a signal.
        // A missing event ID is rejected before any claim or event is written.
        let probe = engine.runtime(&scope.command("signal"))?;
        let error: Value = serde_json::from_str(probe.err.trim()).unwrap_or(Value::Null);
        ensure!(
            probe.code == 2
                && error["error"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("event_id:")),
            "PERFITRSI scheduler requires the host credential"
        );
        Ok(())
    }

    pub(crate) fn interval(&self) -> u64 {
        self.settings.interval_seconds
    }

    pub(crate) fn advance(&self, db: &Db, repo: &Repo, config: &Path) -> Result<Value> {
        advance_with(db, repo, &self.engine(), config)
    }
}

pub fn advance(
    db: &Db,
    repo: &Repo,
    engine: &Path,
    database: &Path,
    config: &Path,
) -> Result<Value> {
    let credential =
        std::env::var("RSI_TOKEN").context("set RSI_TOKEN to the PERFITRSI host credential")?;
    let engine = Engine {
        binary: engine,
        database,
        credential: &credential,
    };
    engine.check_version()?;
    advance_with(db, repo, &engine, config)
}

fn advance_with(db: &Db, repo: &Repo, engine: &Engine<'_>, config: &Path) -> Result<Value> {
    let scope = scope(repo)?;
    let before = engine.request(&scope.command("status"))?;
    let conn = db.conn()?;
    let bound = binding(&conn, repo)?;
    let state = &before["state"];
    signing::check_registration(scope, state)?;
    ensure!(
        before["state"]["epoch"] == bound.epoch && before["state"]["simulated"] == false,
        "PERFITRSI runtime and CTOLoop host have different writer epochs or modes"
    );
    if before["state"]["baseline"] == bound.active {
        let mut stmt = conn.prepare(
            "SELECT p.run_id,p.issue FROM rsi_routes p JOIN runs r ON r.id=p.run_id
             WHERE p.repository=?1 AND p.version=?2 AND (
                 r.status='failed' OR (r.status='needs_input' AND r.detail LIKE '%stopped after %')
             ) AND NOT EXISTS (SELECT 1 FROM rsi_feedback WHERE run_id=p.run_id)
             ORDER BY p.run_id LIMIT 50",
        )?;
        let feedback = stmt
            .query_map(params![repo.repository, bound.active], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (run_id, issue) in feedback {
            let mut signal = scope.command("signal");
            signal["signal"] = json!({"event_id":format!("ctoloop-failure-{run_id}"),
                "evidence_id":format!("ctoloop-run-{run_id}"),"case_id":format!("issue-{issue}"),
                "kind":"failure","version":bound.active});
            engine.request(&signal)?;
            conn.execute(
                "INSERT OR IGNORE INTO rsi_feedback(run_id) VALUES(?)",
                [run_id],
            )?;
        }
    }
    let now = seconds();
    let awaiting = match state["phase"].as_str() {
        Some(kind @ ("replay" | "shadow")) if state["paused"] == false => Some(kind),
        Some("observe") if state["paused"] == false => {
            let due = state["due"].as_i64().unwrap_or_default();
            let grace = state["limits"]["lookup_seconds"].as_i64().unwrap_or(30);
            (now >= due && now < due.saturating_add(grace)).then_some("observed")
        }
        _ => None,
    };
    if let Some(kind) = awaiting {
        if !adapter::has_panel(&conn, repo, &state["snapshot"], kind)? {
            return Ok(
                json!({"phase":"awaiting_panel","kind":kind,"snapshot":state["snapshot"],
                "host":super::status(db, repo)?}),
            );
        }
    }
    let adapter = std::env::current_exe()?;
    let output = run(
        engine
            .command()
            .env("RSI_ADAPTER_ENV", "HOME")
            .args(["worker", "--once"])
            .arg(engine.database)
            .args([&scope.tenant, &scope.project, PROFILE])
            .arg(adapter)
            .arg("--config")
            .arg(config.canonicalize()?)
            .args(["rsi", "--repository", &repo.repository, "dispatch"]),
        "",
        60,
    )?;
    let body = output.checked().context("advancing PERFITRSI")?;
    Ok(serde_json::from_str(&body)?)
}

pub fn monitor(db: &Db, repo: &Repo, input: &Value) -> Result<Value> {
    let worker = ManagedWorker::connect(db, repo)?
        .context("configure repositories.rsi.worker to submit monitoring panels")?;
    let engine = worker.engine();
    let state = engine.request(&scope(repo)?.command("status"))?;
    engine.request(&adapter::monitor(db, repo, &state["state"], input)?)
}
