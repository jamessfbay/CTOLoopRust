use super::{binding, identifier, scope, seconds, signing, Binding, Policy, PROFILE};
use crate::{config::Repo, db::Db, process::hash};
use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};

fn id<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .filter(|s| identifier(s))
        .with_context(|| format!("invalid PERFITRSI {key}"))
}

pub fn status(db: &Db, repo: &Repo) -> Result<Value> {
    let conn = db.conn()?;
    let bound = binding(&conn, repo)?;
    let mut pending = conn.prepare(
        "SELECT request FROM rsi_jobs WHERE repository=? AND receipt IS NULL ORDER BY rowid DESC LIMIT 20",
    )?;
    let jobs = pending
        .query_map([&repo.repository], |row| row.get::<_, Value>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut recent = conn.prepare(
        "SELECT json_object('run_id',p.run_id,'issue',p.issue,'version',p.version,
                'round',p.round,'started',p.started,'status',r.status)
         FROM rsi_routes p JOIN runs r ON r.id=p.run_id
         WHERE p.repository=? ORDER BY p.run_id DESC LIMIT 100",
    )?;
    let runs = recent
        .query_map([&repo.repository], |row| row.get::<_, Value>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(
        json!({"tenant":scope(repo)?.tenant,"project":scope(repo)?.project,"profile":PROFILE,
        "epoch":bound.epoch,"active":bound.active,"canary":bound.canary,
        "canary_percent":if seconds() < bound.expires { bound.percent } else { 0 },
        "expires_at":bound.expires,"pending_evaluations":jobs,"recent_runs":runs}),
    )
}

pub fn stage_panel(db: &Db, repo: &Repo, input: &Value) -> Result<Value> {
    let snapshot = id(input, "snapshot")?;
    let kind = id(input, "kind")?;
    ensure!(
        matches!(kind, "replay" | "shadow" | "observed"),
        "invalid PERFITRSI panel kind"
    );
    let pairs = input["pairs"]
        .as_array()
        .context("expected paired observations")?;
    ensure!(pairs.len() <= 10_000, "PERFITRSI panel too large");
    ensure!(
        pairs.iter().all(|pair| pair["snapshot_id"] == snapshot),
        "panel cases must use the frozen snapshot"
    );
    let mut conn = db.conn()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let bound = binding(&tx, repo)?;
    let known: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM rsi_jobs WHERE repository=? AND
           json_extract(receipt,'$.action')='freeze' AND json_extract(receipt,'$.snapshot')=?
           AND json_extract(receipt,'$.epoch')=?)",
        params![repo.repository, snapshot, bound.epoch],
        |r| r.get(0),
    )?;
    ensure!(known, "PERFITRSI snapshot is not frozen");
    tx.execute(
        "INSERT OR IGNORE INTO rsi_panels(repository,snapshot,kind,pairs) VALUES(?,?,?,?)",
        params![
            repo.repository,
            snapshot,
            kind,
            serde_json::to_string(pairs)?
        ],
    )?;
    let saved: Value = tx.query_row(
        "SELECT pairs FROM rsi_panels WHERE repository=? AND snapshot=? AND kind=?",
        params![repo.repository, snapshot, kind],
        |r| r.get(0),
    )?;
    ensure!(
        saved == input["pairs"],
        "PERFITRSI panel is immutable after staging"
    );
    if let Some(usage) = input.get("usage") {
        ensure!(
            usage["cases"].as_u64() == Some(pairs.len() as u64)
                && usage["tokens"].as_u64().is_some()
                && usage["micros"].as_u64().is_some(),
            "PERFITRSI usage must record case count, tokens and currency millionths"
        );
        tx.execute(
            "INSERT OR IGNORE INTO rsi_panel_usage(repository,snapshot,kind,usage) VALUES(?,?,?,?)",
            params![repo.repository, snapshot, kind, usage],
        )?;
        let saved: Value = tx.query_row(
            "SELECT usage FROM rsi_panel_usage WHERE repository=? AND snapshot=? AND kind=?",
            params![repo.repository, snapshot, kind],
            |row| row.get(0),
        )?;
        ensure!(
            saved == *usage,
            "PERFITRSI usage is immutable after staging"
        );
    }
    tx.commit()?;
    Ok(json!({"snapshot":snapshot,"kind":kind,"cases":pairs.len()}))
}

pub fn dispatch(db: &Db, repo: &Repo, request: &Value) -> Result<Value> {
    let scope = scope(repo)?;
    ensure!(
        request["tenant"] == scope.tenant
            && request["project"] == scope.project
            && request["profile"] == PROFILE
            && request["simulated"] == false,
        "PERFITRSI request scope mismatch"
    );
    let job = id(request, "job_id")?;
    let action = id(request, "action")?;
    let mut conn = db.conn()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let bound = binding(&tx, repo)?;
    ensure!(
        request["epoch"] == bound.epoch,
        "PERFITRSI writer epoch changed"
    );
    fence_worker(&tx, repo, &bound, request)?;
    tx.commit()?;
    // Keep the latest lease generation even if evaluating or signing the effect fails.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let bound = binding(&tx, repo)?;
    ensure!(
        request["epoch"] == bound.epoch,
        "PERFITRSI writer epoch changed"
    );
    fence_worker(&tx, repo, &bound, request)?;
    let mut canonical = request.clone();
    canonical
        .as_object_mut()
        .context("invalid PERFITRSI dispatch")?
        .remove("worker_fence");
    let existing: Option<(Value, Option<Value>)> = tx
        .query_row(
            "SELECT request,receipt FROM rsi_jobs WHERE repository=? AND id=?",
            params![repo.repository, job],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let original = if let Some((original, receipt)) = existing {
        ensure!(
            if action == "lookup" {
                request["original_action"] == original["action"]
            } else {
                canonical == original
            },
            "PERFITRSI job identity changed"
        );
        if let Some(receipt) = receipt {
            tx.commit()?;
            return Ok(receipt);
        }
        original
    } else if action == "lookup" {
        tx.commit()?;
        return Ok(json!({"absent":job}));
    } else {
        ensure!(
            request["schema"] == "perfit-rsi-job/v1",
            "unsupported PERFITRSI job protocol"
        );
        canonical
    };
    let mut reply = effect(&tx, repo, &bound, &original)?;
    if let Some(receipt) = &mut reply {
        signing::attach(scope, receipt)?;
    }
    tx.execute(
        "INSERT INTO rsi_jobs(repository,id,request,receipt) VALUES(?,?,?,?)
         ON CONFLICT(repository,id) DO UPDATE SET receipt=excluded.receipt",
        params![repo.repository, job, original, reply.as_ref()],
    )?;
    tx.commit()?;
    reply.context("PERFITRSI paired evaluation is awaiting a panel")
}

fn fence_worker(conn: &Connection, repo: &Repo, bound: &Binding, job: &Value) -> Result<()> {
    let saved: Option<i64> = conn
        .query_row(
            "SELECT generation FROM rsi_worker_fence WHERE repository=? AND epoch=?",
            params![repo.repository, bound.epoch],
            |row| row.get(0),
        )
        .optional()?;
    let Some(value) = job.get("worker_fence") else {
        ensure!(
            saved.is_none(),
            "PERFITRSI dispatch lacks the active worker fence"
        );
        return Ok(());
    };
    let generation = value
        .as_i64()
        .filter(|n| *n > 0)
        .context("invalid PERFITRSI worker fence")?;
    ensure!(
        saved.is_none_or(|n| generation >= n),
        "stale PERFITRSI worker fence"
    );
    conn.execute(
        "INSERT INTO rsi_worker_fence(repository,epoch,generation) VALUES(?,?,?)
         ON CONFLICT(repository,epoch) DO UPDATE SET generation=excluded.generation",
        params![repo.repository, bound.epoch, generation],
    )?;
    Ok(())
}

pub(super) fn has_panel(
    conn: &Connection,
    repo: &Repo,
    snapshot: &Value,
    kind: &str,
) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM rsi_panels WHERE repository=? AND snapshot=? AND kind=?)",
        params![repo.repository, snapshot.as_str(), kind],
        |row| row.get(0),
    )?)
}

fn effect(conn: &Connection, repo: &Repo, bound: &Binding, job: &Value) -> Result<Option<Value>> {
    let action = id(job, "action")?;
    let version = id(&job["candidate"], "version")?;
    ensure!(
        job["baseline"] == bound.active && job["candidate"]["parent"] == bound.active,
        "PERFITRSI baseline differs from host binding"
    );
    let round = job["round"]
        .as_i64()
        .filter(|n| *n > 0)
        .context("invalid PERFITRSI round")?;
    let approved =
        job["approval"]["decision"] == "approve" && id(&job["approval"], "binding").is_ok();
    let mut receipt = json!({"version":version,"units":job["reserved_units"]});
    for key in [
        "tenant",
        "project",
        "profile",
        "epoch",
        "round",
        "simulated",
        "job_id",
        "action",
    ] {
        receipt[key] = job[key].clone();
    }
    match action {
        "freeze" => {
            ensure!(
                bound.canary.is_none(),
                "PERFITRSI cannot freeze during an unsettled rollout"
            );
            let policy: Policy = serde_json::from_value(job["candidate"]["patch"].clone())?;
            policy.validate()?;
            let raw = serde_json::to_string(&policy)?;
            let active: String = conn.query_row(
                "SELECT policy FROM rsi_versions WHERE repository=? AND version=?",
                params![repo.repository, bound.active],
                |r| r.get(0),
            )?;
            ensure!(
                active != raw,
                "PERFITRSI candidate must change the active policy"
            );
            conn.execute(
                "INSERT OR IGNORE INTO rsi_versions(repository,version,policy) VALUES(?,?,?)",
                params![repo.repository, version, raw],
            )?;
            let saved: String = conn.query_row(
                "SELECT policy FROM rsi_versions WHERE repository=? AND version=?",
                params![repo.repository, version],
                |r| r.get(0),
            )?;
            ensure!(
                saved == raw && version != bound.active,
                "PERFITRSI candidate policy changed"
            );
            receipt["snapshot"] = json!(hash(job["job_id"].to_string()));
            receipt["active"] = json!(bound.active);
            receipt["canary"] = Value::Null;
        }
        "replay" | "shadow" | "observed" => {
            let snapshot = id(job, "snapshot")?;
            let pairs: Option<Value> = conn
                .query_row(
                    "SELECT pairs FROM rsi_panels WHERE repository=? AND snapshot=? AND kind=?",
                    params![repo.repository, snapshot, action],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(pairs) = pairs else { return Ok(None) };
            if !job["resource_cap"].is_null() {
                receipt["usage"] = conn.query_row(
                    "SELECT usage FROM rsi_panel_usage WHERE repository=? AND snapshot=? AND kind=?",
                    params![repo.repository, snapshot, action], |row| row.get::<_, Value>(0),
                ).optional()?.context("PERFITRSI quota requires measured usage with the panel")?;
                let usage = &receipt["usage"];
                ensure!(
                    ["cases", "tokens", "micros"].iter().all(|key| {
                        usage[*key]
                            .as_u64()
                            .zip(job["resource_cap"][*key].as_u64())
                            .is_some_and(|(used, cap)| used <= cap)
                    }),
                    "PERFITRSI panel exceeds its reserved quota"
                );
            }
            if action == "observed" {
                require_rollout(bound, version, round)?;
                observed(conn, repo, job, &pairs, &mut receipt)?;
                receipt["active"] = json!(bound.active);
                receipt["canary"] = json!(bound.canary);
                receipt["canary_percent"] = json!(bound.percent);
            }
            receipt["kind"] = json!(action);
            receipt["snapshot"] = json!(snapshot);
            receipt["pairs"] = pairs;
        }
        "canary" => {
            ensure!(
                approved && bound.canary.is_none() && round > bound.round,
                "PERFITRSI canary requires independent approval and a fresh round"
            );
            let percent = job["canary_percent"]
                .as_i64()
                .filter(|n| (1..=25).contains(n))
                .context("invalid PERFITRSI canary percentage")?;
            let window = job["window_seconds"]
                .as_i64()
                .filter(|n| (1..=2_592_000).contains(n))
                .context("invalid PERFITRSI canary window")?;
            let registered: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM rsi_versions WHERE repository=? AND version=?)",
                params![repo.repository, version],
                |r| r.get(0),
            )?;
            ensure!(registered, "PERFITRSI candidate was not frozen");
            conn.execute(
                "UPDATE rsi_binding SET canary=?,percent=?,expires=?,round=? WHERE repository=?",
                params![version, percent, seconds() + window, round, repo.repository],
            )?;
            readback(conn, repo, &mut receipt)?;
        }
        "promote" | "rollback" => {
            require_rollout(bound, version, round)?;
            ensure!(
                action == "rollback" || approved,
                "PERFITRSI promotion requires independent approval"
            );
            let active = if action == "promote" {
                version
            } else {
                &bound.active
            };
            conn.execute(
                "UPDATE rsi_binding SET active=?,canary=NULL,percent=0,expires=0 WHERE repository=?",
                params![active, repo.repository],
            )?;
            readback(conn, repo, &mut receipt)?;
        }
        _ => bail!("unsupported PERFITRSI host action"),
    }
    Ok(Some(receipt))
}

fn require_rollout(bound: &Binding, version: &str, round: i64) -> Result<()> {
    ensure!(
        bound.canary.as_deref() == Some(version) && bound.round == round,
        "PERFITRSI canary binding differs from the requested round"
    );
    Ok(())
}

fn readback(conn: &Connection, repo: &Repo, receipt: &mut Value) -> Result<()> {
    let confirmed = binding(conn, repo)?;
    receipt["active"] = json!(confirmed.active);
    receipt["canary"] = json!(confirmed.canary);
    receipt["canary_percent"] = json!(confirmed.percent);
    Ok(())
}

fn observed(
    conn: &Connection,
    repo: &Repo,
    job: &Value,
    pairs: &Value,
    receipt: &mut Value,
) -> Result<()> {
    let end = job["observe_after"]
        .as_i64()
        .context("missing PERFITRSI observation deadline")?;
    let window = job["window_seconds"]
        .as_i64()
        .filter(|n| (1..=2_592_000).contains(n))
        .context("invalid PERFITRSI observation window")?;
    let start = end
        .checked_sub(window)
        .context("invalid PERFITRSI observation window")?;
    let now = seconds();
    ensure!(
        start > 0 && now >= end,
        "PERFITRSI canary observation window is still open"
    );
    let round = job["round"].as_i64().context("missing PERFITRSI round")?;
    let version = id(&job["candidate"], "version")?;
    receipt["allocation"] = online(
        conn,
        repo,
        pairs,
        &Cohort {
            round,
            version,
            baseline: id(job, "baseline")?,
            start,
            end,
        },
    )?;
    receipt["window_start"] = json!(start);
    receipt["window_end"] = json!(now);
    Ok(())
}

struct Cohort<'a> {
    round: i64,
    version: &'a str,
    baseline: &'a str,
    start: i64,
    end: i64,
}

fn online(conn: &Connection, repo: &Repo, pairs: &Value, cohort: &Cohort<'_>) -> Result<Value> {
    let Cohort {
        round,
        version,
        baseline,
        start,
        end,
    } = cohort;
    let mut check = conn.prepare(
        "SELECT d.phase='delivery' FROM rsi_routes p JOIN run_decisions d ON d.run_id=p.run_id
         WHERE p.repository=?1 AND p.round=?2 AND p.version=?3 AND p.issue=?4 AND p.run_id=?5
           AND p.started>=?6 AND p.started<?7 AND unixepoch(d.created_at) BETWEEN ?6 AND ?7
           AND ((d.phase='delivery' AND d.result='pr-open') OR d.phase='terminal')
         ORDER BY d.id DESC LIMIT 1",
    )?;
    for pair in pairs.as_array().context("invalid PERFITRSI observations")? {
        let candidate = &pair["candidate"];
        let run: i64 = id(candidate, "evidence_id")?
            .strip_prefix("ctoloop-run-")
            .context("online candidate evidence must identify a CTOLoop run")?
            .parse()?;
        let issue: i64 = id(pair, "case_id")?
            .strip_prefix("issue-")
            .context("online case must identify a GitHub issue")?
            .parse()?;
        let accepted: Option<bool> = check
            .query_row(
                params![repo.repository, round, version, issue, run, start, end],
                |row| row.get(0),
            )
            .optional()?;
        ensure!(
            accepted.is_some() && candidate["accepted"].as_bool() == accepted,
            "PERFITRSI online observation does not match a completed canary run"
        );
    }
    let (canary, control): (i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(round=?2 AND version=?3),0),
                COALESCE(SUM(round IS NULL AND version=?4),0)
         FROM rsi_routes WHERE repository=?1 AND started>=?5 AND started<?6",
        params![repo.repository, round, version, baseline, start, end],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(json!({"canary":canary,"control":control}))
}

pub(super) fn monitor(db: &Db, repo: &Repo, state: &Value, input: &Value) -> Result<Value> {
    let conn = db.conn()?;
    let bound = binding(&conn, repo)?;
    let round = state["round"].as_i64().context("missing PERFITRSI round")?;
    let version = id(&state["candidate"], "version")?;
    let baseline = id(state, "baseline")?;
    let snapshot = id(state, "snapshot")?;
    let due = state["due"]
        .as_i64()
        .context("missing PERFITRSI observation deadline")?;
    let window = state["window_seconds"]
        .as_i64()
        .context("missing PERFITRSI observation window")?;
    let start = due
        .checked_sub(window)
        .context("invalid PERFITRSI observation window")?;
    let now = seconds();
    ensure!(
        state["phase"] == "observe"
            && state["epoch"] == bound.epoch
            && bound.active == baseline
            && now >= start
            && now < due
            && input["snapshot"] == snapshot,
        "PERFITRSI monitoring requires the current canary window and snapshot"
    );
    require_rollout(&bound, version, round)?;
    let pairs = &input["pairs"];
    let allocation = online(
        &conn,
        repo,
        pairs,
        &Cohort {
            round,
            version,
            baseline,
            start,
            end: now + 1,
        },
    )?;
    let mut command = scope(repo)?.command("monitor");
    for (key, value) in [
        ("look_id", json!(id(input, "look_id")?)),
        ("epoch", json!(bound.epoch)),
        ("baseline", json!(baseline)),
        ("version", json!(version)),
        ("snapshot", json!(snapshot)),
        ("canary_percent", json!(bound.percent)),
        ("window_start", json!(start)),
        ("pairs", pairs.clone()),
        ("allocation", allocation),
    ] {
        command[key] = value;
    }
    signing::attach(scope(repo)?, &mut command)?;
    Ok(command)
}
