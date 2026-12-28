use super::{binding, scope, PROFILE};
use crate::{config::Repo, db::Db, process::run};
use anyhow::{ensure, Context, Result};
use rusqlite::params;
use serde_json::{json, Value};
use std::{path::Path, process::Command};

fn request(engine: &Path, database: &Path, input: &Value) -> Result<Value> {
    let reply = run(
        Command::new(engine).arg("runtime").arg(database),
        &input.to_string(),
        30,
    )?
    .checked()?;
    Ok(serde_json::from_str(&reply)?)
}

pub fn advance(
    db: &Db,
    repo: &Repo,
    engine: &Path,
    database: &Path,
    config: &Path,
) -> Result<Value> {
    ensure!(
        engine.is_absolute() && engine.is_file(),
        "pass the absolute path to the native PERFITRSI binary"
    );
    let version = run(Command::new(engine).arg("--version"), "", 10)?.checked()?;
    ensure!(
        version == "rsi 0.11.0",
        "CTOLoop PERFITRSI host expects native rsi 0.11.0"
    );
    let scope = scope(repo)?;
    let before = request(engine, database, &scope.command("status"))?;
    let conn = db.conn()?;
    let bound = binding(&conn, repo)?;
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
            request(engine, database, &signal)?;
            conn.execute(
                "INSERT OR IGNORE INTO rsi_feedback(run_id) VALUES(?)",
                [run_id],
            )?;
        }
    }
    let adapter = std::env::current_exe()?;
    let output = run(
        Command::new(engine)
            .args(["worker", "--once"])
            .arg(database)
            .args([&scope.tenant, &scope.project, PROFILE])
            .arg(adapter)
            .arg("--config")
            .arg(config.canonicalize()?)
            .args(["rsi", "--repository", &repo.repository, "dispatch"]),
        "",
        60,
    )?;
    if output.code != 0
        && output
            .err
            .contains("PERFITRSI paired evaluation is awaiting a panel")
    {
        return Ok(json!({"phase":"awaiting_panel","host":super::status(db, repo)?}));
    }
    let body = output.checked().context("advancing PERFITRSI")?;
    Ok(serde_json::from_str(&body)?)
}
