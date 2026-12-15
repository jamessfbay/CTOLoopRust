use ctoloop_rust::{
    config::{Budget, Runtime},
    db::{pause, when, Db},
    queue::Outcome,
};
use rusqlite::Connection;
use serde_json::json;
use std::sync::{Arc, Barrier};
use tempfile::TempDir;

struct Fixture {
    _tmp: TempDir,
    db: Db,
}
fn setup() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path(), Runtime::default()).unwrap();
    Fixture { _tmp: dir, db }
}
fn add(db: &Db, id: &str, kind: &str) {
    assert!(db
        .enqueue(id, "org/repo", 7, kind, json!({"issue_number":7}), false)
        .unwrap());
}
fn done() -> Outcome {
    Outcome::Done("done".into())
}
fn watch() -> Outcome {
    Outcome::Watch(
        "awaiting_ci".into(),
        "org/repo#9".into(),
        json!({"checks":"pending"}).to_string(),
    )
}
fn expire(db: &Db) {
    db.conn()
        .unwrap()
        .execute(
            "UPDATE durable_workflows SET lease_expires_at=?",
            [when(-1)],
        )
        .unwrap();
}
fn wake(db: &Db) {
    db.conn()
        .unwrap()
        .execute("UPDATE durable_workflows SET next_wake_at=''", [])
        .unwrap();
}
#[test]
fn legacy_schema() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("state")).unwrap();
    let path = tmp.path().join("state/runs.sqlite3");
    let c = Connection::open(&path).unwrap();
    c.execute_batch("CREATE TABLE runs(id INTEGER PRIMARY KEY,issue_number INTEGER,branch TEXT,status TEXT,detail TEXT,created_at TEXT,updated_at TEXT);INSERT INTO runs VALUES(1,7,'old','answered','done','then','then');").unwrap();
    let db = Db::open(tmp.path(), Runtime::default()).unwrap();
    assert!(db.history(None).unwrap()[0].contains("answered"));
    assert_eq!(db.start("org/repo", 10, "new").unwrap(), 2);
}
#[test]
fn idempotent_enqueue() {
    let f = setup();
    let d = &f.db;
    add(d, "x", "issue-delivery");
    assert!(!d
        .enqueue("x", "org/repo", 7, "issue-delivery", json!({}), true)
        .unwrap());
    let j = d.acquire().unwrap().unwrap();
    j.apply(Ok(done())).unwrap();
    assert!(d
        .enqueue(
            "x",
            "org/repo",
            7,
            "issue-delivery",
            json!({"new":true}),
            true
        )
        .unwrap());
    let k = d.acquire().unwrap().unwrap();
    assert_eq!(k.data, json!({"new":true}));
    assert!(j.heartbeat().is_err());
}
#[test]
fn exclusive_claim() {
    let f = setup();
    let db = &f.db;
    add(db, "x", "issue-delivery");
    let gate = Arc::new(Barrier::new(5));
    let outcomes = std::thread::scope(|s| {
        let handles = (0..5)
            .map(|_| {
                let b = gate.clone();
                s.spawn(move || {
                    b.wait();
                    db.acquire().unwrap().is_some()
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .filter(|x| *x)
            .count()
    });
    assert_eq!(outcomes, 1)
}
#[test]
fn repeated_lease_expiry() {
    let f = setup();
    let db = &f.db;
    add(db, "x", "issue-delivery");
    for _ in 0..4 {
        let old = db.acquire().unwrap().unwrap();
        expire(db);
        assert!(old.heartbeat().is_err());
        assert!(old.save("late", json!({})).is_err());
        assert!(old.apply(Ok(done())).is_err())
    }
    assert!(db.acquire().unwrap().is_none());
    assert_eq!(db.status("x").unwrap()["status"], "failed")
}
#[test]
fn a_run_is_created_only_with_a_current_lease_and_an_empty_checkpoint() {
    let f = setup();
    let db = &f.db;
    add(db, "x", "issue-delivery");
    let first = db.acquire().unwrap().unwrap();
    expire(db);
    assert!(first.start_run("test-branch").is_err());
    assert!(db.history(None).unwrap().is_empty());
    let recovered = db.acquire().unwrap().unwrap();
    let id = recovered.start_run("test-branch").unwrap();
    assert_eq!(db.status("x").unwrap()["payload"]["run_id"], id);
    assert!(recovered.start_run("test-branch").is_err());
    assert_eq!(db.history(None).unwrap().len(), 1);
}
#[test]
fn stalled_heartbeat_is_fenced() {
    let f = setup();
    let db = &f.db;
    add(db, "x", "issue-delivery");
    let old = db.acquire().unwrap().unwrap();
    db.conn()
        .unwrap()
        .execute("UPDATE durable_workflows SET progress_at=?", [when(-2000)])
        .unwrap();
    old.heartbeat().unwrap();
    let j = db.acquire().unwrap().unwrap();
    assert!(old.apply(Ok(done())).is_err());
    j.apply(Ok(done())).unwrap();
    assert_eq!(db.status("x").unwrap()["recovery_attempts"], 1)
}
#[test]
fn deadline_fails_waiter() {
    let f = setup();
    let db = &f.db;
    add(db, "x", "pr-lifecycle");
    db.acquire().unwrap().unwrap().apply(Ok(watch())).unwrap();
    db.conn()
        .unwrap()
        .execute("UPDATE durable_workflows SET deadline_at=?", [when(-1)])
        .unwrap();
    assert!(db.acquire().unwrap().is_none());
    assert_eq!(db.status("x").unwrap()["status"], "failed");
    assert!(!db
        .notify("x", "k", "github-pr", "org/repo#9", json!({}))
        .unwrap());
}
#[test]
fn event_replay_and_retry() {
    let f = setup();
    let db = &f.db;
    add(db, "x", "pr-lifecycle");
    db.acquire().unwrap().unwrap().apply(Ok(watch())).unwrap();
    for (key, kind, id, expected) in [
        ("k", "wrong", "org/repo#9", false),
        ("k", "github-pr", "org/repo#8", false),
        ("k", "github-pr", "org/repo#9", true),
        ("k", "github-pr", "org/repo#9", false),
    ] {
        assert_eq!(db.notify("x", key, kind, id, json!({})).unwrap(), expected)
    }
    let j = db.acquire().unwrap().unwrap();
    j.save("checkpoint", json!({"commit":"123"})).unwrap();
    j.apply(Err(anyhow::anyhow!("temporary"))).unwrap();
    let count = || {
        db.conn()
            .unwrap()
            .query_row(
                "SELECT count(*) FROM workflow_events WHERE processed_at IS NULL",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap()
    };
    assert_eq!(count(), 1);
    wake(db);
    let next = db.acquire().unwrap().unwrap();
    assert_eq!(next.data["commit"], "123");
    next.apply(Ok(watch())).unwrap();
    assert_eq!(count(), 0);
    assert!(!db
        .notify("x", "k", "github-pr", "org/repo#9", json!({}))
        .unwrap());
}
#[test]
fn incoming_event_during_observation_is_preserved() {
    let f = setup();
    let db = &f.db;
    add(db, "x", "pr-lifecycle");
    db.acquire().unwrap().unwrap().apply(Ok(watch())).unwrap();
    db.conn()
        .unwrap()
        .execute("UPDATE durable_workflows SET status='pending'", [])
        .unwrap();
    let j = db.acquire().unwrap().unwrap();
    assert!(db
        .notify("x", "late", "github-pr", "org/repo#9", json!({}))
        .unwrap());
    j.apply(Ok(watch())).unwrap();
    assert_eq!(db.status("x").unwrap()["status"], "pending");
    db.acquire().unwrap().unwrap().apply(Ok(done())).unwrap()
}
#[test]
fn issue_and_production_serialization() {
    let f = setup();
    let db = &f.db;
    add(db, "deploy1", "production-update");
    add(db, "deploy2", "production-update");
    add(db, "issue", "issue-delivery");
    let j = db.acquire().unwrap().unwrap();
    assert_eq!(j.key, "deploy1");
    assert!(db.acquire().unwrap().is_none());
    j.apply(Err(anyhow::anyhow!("retry"))).unwrap();
    let i = db.acquire().unwrap().unwrap();
    assert_eq!(i.key, "issue");
    i.apply(Ok(done())).unwrap();
    assert!(db.acquire().unwrap().is_none());
    wake(db);
    let j = db.acquire().unwrap().unwrap();
    assert_eq!(j.key, "deploy1");
    j.apply(Ok(done())).unwrap();
    assert_eq!(db.acquire().unwrap().unwrap().key, "deploy2");
}
#[test]
fn different_repos_can_progress() {
    let f = setup();
    let db = &f.db;
    add(db, "a", "issue-delivery");
    db.enqueue("b", "other/repo", 1, "issue-delivery", json!({}), false)
        .unwrap();
    assert!(db.acquire().unwrap().is_some());
    assert!(db.acquire().unwrap().is_some());
}
#[test]
fn pause_is_terminal() {
    let f = setup();
    let db = &f.db;
    add(db, "a", "issue-delivery");
    db.acquire()
        .unwrap()
        .unwrap()
        .apply(Err(pause("decision")))
        .unwrap();
    wake(db);
    assert!(db.acquire().unwrap().is_none());
    assert_eq!(db.status("a").unwrap()["status"], "needs_input")
}
#[test]
fn stopped_after_failure_budget() {
    let mut f = setup();
    f.db.rt.max_execution_attempts = 2;
    let db = &f.db;
    add(db, "a", "issue-delivery");
    for _ in 0..2 {
        db.acquire()
            .unwrap()
            .unwrap()
            .apply(Err(anyhow::anyhow!("down")))
            .unwrap();
        wake(db)
    }
    assert_eq!(db.status("a").unwrap()["status"], "failed");
    assert!(db.acquire().unwrap().is_none());
}
#[test]
fn durable_spend() {
    let f = setup();
    let db = &f.db;
    let run = db.start("a/b", 1, "new").unwrap();
    let b = Budget {
        max_tokens_per_issue: 20,
        max_agent_calls_per_issue: 2,
        max_runtime_minutes: 1,
    };
    assert!(db.budget(run, &b, true).unwrap() <= 60);
    assert!(db.budget(run, &b, true).is_err());
    db.account(run, 10).unwrap();
    db.budget(run, &b, true).unwrap();
    db.account(run, 12).unwrap();
    assert!(db.budget(run, &b, false).is_err());
    assert_eq!(db.report(run).unwrap()["spend"]["tokens"], 22);
    db.conn()
        .unwrap()
        .execute("UPDATE workflow_spend SET started=0,tokens=0", [])
        .unwrap();
    assert!(db.budget(run, &b, false).is_err());
}
#[test]
fn accepted_deployment_cannot_be_reopened() {
    let f = setup();
    let db = &f.db;
    let id = db.start("a/b", 1, "new").unwrap();
    db.finish(id, "production-updated", "done").unwrap();
    db.finish(id, "pr-open", "late").unwrap();
    assert!(db.history(None).unwrap()[0].contains("production-updated"))
}
