//! Offline example. Simulate an event source and reopen the SQLite queue between events.
use anyhow::{ensure, Context, Result};
use ctoloop_rust::{db::Db, queue::Outcome};
use serde_json::json;
const KEY: &str = "pr:example/repo:101";
const RESOURCE: &str = "example/repo#101";

fn main() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = Db::open(root.path(), Default::default())?;
    db.enqueue(
        KEY,
        "example/repo",
        100,
        "pr-lifecycle",
        json!({"pr_number":101}),
        false,
    )?;
    drop(db);
    for (i, state) in ["awaiting_review", "awaiting_merge", "completed"]
        .iter()
        .enumerate()
    {
        let db = Db::open(root.path(), Default::default())?;
        let observation = json!({"state":state});
        if i > 0 {
            let key = format!("delivery-{i}");
            let send = || db.notify(KEY, &key, "github-pr", RESOURCE, observation.clone());
            ensure!(send()? && !send()?, "event was lost or duplicated");
        }
        let job = db.acquire()?.context("missing job")?;
        job.heartbeat()?;
        let outcome = if *state == "completed" {
            Outcome::Done(state.to_string())
        } else {
            Outcome::Watch(state.to_string(), RESOURCE.into(), observation.to_string())
        };
        job.apply(Ok(outcome))?;
        let current = db.status(KEY)?;
        ensure!(current["iteration"] == i + 1 && current["state"] == *state);
        println!(
            "{}  {}  {}",
            current["iteration"], current["state"], current["status"]
        );
    }
    ensure!(Db::open(root.path(), Default::default())?
        .acquire()?
        .is_none());
    Ok(())
}
