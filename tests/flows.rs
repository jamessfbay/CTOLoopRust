use ctoloop_rust::{config::Runtime, db::Db, process::git};
use serde_json::{json, Value as V};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

const JOB: &str = "issue:org/repo:7";
const PR: &str = "pr:org/repo:8";
const UPDATE: &str = "production:org/repo:8";
const COMPETE:&str="[workflow.compete]\nenabled=true\ntrigger_after_failures=0\n[workflow.strategy]\nallow_parallel=true\nmax_workers=3";
struct Fixture {
    dir: TempDir,
    db: Db,
}
impl Fixture {
    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn write(&self, name: &str, body: &str) {
        fs::write(self.at(name), body).unwrap()
    }
    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.at(name)).unwrap_or_default()
    }
    fn new(options: &str, repo: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path(), Runtime::default()).unwrap();
        let f = Self { dir, db };
        let p = f.dir.path();
        let checkout = f.at("repo");
        git(p, &["init", "repo"]).unwrap();
        for args in [
            &["symbolic-ref", "HEAD", "refs/heads/main"],
            &["config", "user.name", "Tests"],
            &["config", "user.email", "tests@example.com"],
        ] {
            git(&checkout, args).unwrap();
        }
        f.write("repo/protected", "0");
        git(&checkout, &["add", "."]).unwrap();
        git(&checkout, &["commit", "-m", "baseline"]).unwrap();
        git(p, &["clone", "--bare", "repo", "remote.git"]).unwrap();
        git(
            &checkout,
            &[
                "remote",
                "add",
                "origin",
                f.at("remote.git").to_str().unwrap(),
            ],
        )
        .unwrap();
        fs::create_dir(f.at("bin")).unwrap();
        for name in ["git", "gh", "codex", "check", "cargo-audit", "curl"] {
            let dest = f.at("bin").join(name);
            fs::copy(Path::new("tests/fixtures").join(name), &dest).unwrap();
            fs::set_permissions(dest, fs::Permissions::from_mode(0o755)).unwrap();
        }
        f.write("issue",r#"{"number":7,"state":"OPEN","author":{"login":"alice"},"user":{"login":"alice"},"title":"Example","body":"make a change","labels":[{"name":"agent:ready"}],"comments":[],"url":"issue-url"}"#);
        f.write("lifecycle",r#"{"state":"OPEN","headRefOid":"abc","baseRefName":"main","statusCheckRollup":[],"reviews":[],"isDraft":false}"#);
        f.write(
            "config.toml",
            &format!(
                r#"
[workflow]
enabled=true
max_iterations=3
[workflow.oracle]
enabled=true
{options}
[[repositories]]
repository="org/repo"
path="{0}/repo"
worktree_root="{0}/work"
frozen_paths=["protected"]
{repo}
[[repositories.validation]]
name="tests"
argv=["check","tests"]
"#,
                p.display()
            ),
        );
        f
    }
    fn command(&self) -> Command {
        self.program(env!("CARGO_BIN_EXE_ctoloop"))
    }
    fn program(&self, path: &str) -> Command {
        let mut c = Command::new(path);
        let real = Command::new("which").arg("git").output().unwrap();
        c.current_dir(self.dir.path())
            .env("REAL_GIT", String::from_utf8(real.stdout).unwrap().trim())
            .env("FIX", self.dir.path())
            .env("HOME", self.dir.path())
            .env("GH_TOKEN", "dummy")
            .env("CTOLOOP_BIN", env!("CARGO_BIN_EXE_ctoloop"))
            .env_remove("CTOLOOP_LOG_FILE")
            .env_remove("CTOLOOP_PID_FILE")
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.at("bin").display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .env_remove("CTOLOOP_CONFIG");
        c
    }
    fn script(&self, name: &str, args: &[&str]) -> String {
        fs::copy(name, self.at(name)).unwrap();
        let out = self.program("bash").arg(name).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn run(&self, args: &[&str]) -> String {
        let o = self.command().args(args).output().unwrap();
        assert!(
            o.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    }
    fn status(&self, key: &str) -> V {
        self.db.status(key).unwrap()
    }
    fn tick(&self) {
        self.run(&["drain", "--limit", "1"]);
    }
    fn go(&self) -> V {
        self.run(&["patch-issue", "--issue", "7"]);
        self.tick();
        self.status(JOB)
    }
    fn wake(&self) {
        self.db
            .conn()
            .unwrap()
            .execute(
                "UPDATE durable_workflows SET next_wake_at='' WHERE status='pending'",
                [],
            )
            .unwrap();
    }
    fn expect(&self, key: &str, status: &str) {
        let j = self.status(key);
        assert_eq!(
            j["status"],
            status,
            "job {j}, log {}, model {}",
            self.read("log"),
            self.read("model")
        );
    }
    fn publish(&self) -> V {
        let j = self.go();
        self.expect(JOB, "completed");
        let commit = git(
            &self.at("remote.git"),
            &["rev-parse", "refs/heads/codex/issue-7-example"],
        )
        .unwrap();
        assert_eq!(j["payload"]["commit_sha"], commit);
        assert_eq!(
            j["payload"]["accepted_tree"],
            git(
                &self.at("remote.git"),
                &["rev-parse", &format!("{commit}^{{tree}}")]
            )
            .unwrap()
        );
        assert!(!self.read("log").lines().any(|s| s.starts_with("run ")));
        assert_eq!(self.at("work").read_dir().unwrap().count(), 0);
        j
    }
}
#[test]
fn local_validation_omits_remote_checks_and_tracks_review() {
    let f = Fixture::new("[github]\nobserve_checks=false", "");
    let j = f.publish();
    let sha = &j["payload"]["commit_sha"];
    f.write(
        "lifecycle",
        &json!({"state":"OPEN","headRefOid":sha,"baseRefName":"main","isDraft":false,"reviews":[]})
            .to_string(),
    );
    f.tick();
    assert_eq!(f.status(PR)["state"], "awaiting_merge");
    f.write("lifecycle", &json!({"state":"OPEN","headRefOid":sha,"baseRefName":"main","reviews":[{"author":{"login":"sam"},"state":"CHANGES_REQUESTED"}]}).to_string());
    f.run(&[
        "workflow-event",
        "--id",
        PR,
        "--key",
        "changed",
        "--type",
        "github-pr",
        "--resource",
        "org/repo#8",
    ]);
    f.tick();
    assert_eq!(f.status(PR)["state"], "review_changes_requested");
    assert!(!f.read("log").contains("statusCheckRollup"));
}
#[test]
fn changed_pr_head_stays_changed_across_observations_and_restart() {
    let f = Fixture::new("[github]\nobserve_checks=false", "");
    let delivery = f.publish();
    let original = delivery["payload"]["commit_sha"].as_str().unwrap();
    let changed = "a".repeat(40);
    f.write(
        "lifecycle",
        &json!({"state":"OPEN","headRefOid":changed,"baseRefName":"main"}).to_string(),
    );
    // Simulate a watcher saved by the legacy version after it overwrote its baseline.
    f.db.conn()
        .unwrap()
        .execute(
            "UPDATE durable_workflows SET payload=json_set(
                 json_remove(payload, '$.accepted_head_sha'), '$.head_sha', ?1)
             WHERE id=?2",
            rusqlite::params![changed, PR],
        )
        .unwrap();
    f.tick();
    assert_eq!(f.status(PR)["state"], "head_changed");
    assert_eq!(f.status(PR)["payload"]["accepted_head_sha"], original);
    for (key, head, expected) in [
        ("still-changed", changed.as_str(), "head_changed"),
        ("restored", original, "awaiting_merge"),
    ] {
        f.write(
            "lifecycle",
            &json!({"state":"OPEN","headRefOid":head,"baseRefName":"main"}).to_string(),
        );
        f.run(&[
            "workflow-event",
            "--id",
            PR,
            "--key",
            key,
            "--type",
            "github-pr",
            "--resource",
            "org/repo#8",
        ]);
        f.tick();
        assert_eq!(f.status(PR)["state"], expected);
    }
}

#[test]
fn full_loop_local_git_and_pr_event() {
    let f = Fixture::new("", "");
    let j = f.publish();
    let id = j["payload"]["run_id"].as_i64().unwrap();
    let r = f.db.report(id).unwrap();
    assert_eq!(r["spend"]["calls"], 3);
    assert_eq!(r["spend"]["tokens"], 30);
    assert_eq!(
        r["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["phase"] == "receipt")
            .count(),
        2
    );
    assert!(f.read("model").contains("verify read-only"));
    f.tick();
    f.expect(PR, "waiting");
    f.write(
        "lifecycle",
        r#"{"state":"MERGED","headRefOid":"abc","baseRefName":"main"}"#,
    );
    for expected in [true, false] {
        let out = f.run(&[
            "workflow-event",
            "--id",
            PR,
            "--key",
            "merge-1",
            "--resource",
            "org/repo#8",
            "--type",
            "github-pr",
        ]);
        assert_eq!(
            serde_json::from_str::<V>(&out).unwrap()["accepted"],
            expected
        );
    }
    f.tick();
    f.expect(PR, "completed");
    assert!(f.run(&["history"]).contains("\tpr-merged\t"));
    assert!(f
        .run(&["history", "--run-id", &id.to_string()])
        .contains("delivery"));
    assert!(f
        .run(&["evidence", "--run-id", &id.to_string()])
        .contains("acceptance"));
    assert!(f
        .run(&["workflow-status", "--id", PR])
        .contains("completed"));
}
#[test]
fn question_creates_no_worktree() {
    let f = Fixture::new("", "");
    f.write("answer", "");
    f.go();
    f.expect(JOB, "completed");
    assert!(!f.at("work").exists());
    assert!(f.read("log").contains("42"));
    assert!(!f.read("log").contains("pr create"))
}
#[test]
fn competing_scores() {
    let f = Fixture::new(COMPETE, "score_command=\"tests\"");
    f.publish();
    assert_eq!(
        git(
            &f.at("remote.git"),
            &["show", "codex/issue-7-example:score"]
        )
        .unwrap(),
        "3"
    );
    assert_eq!(f.read("model").matches("implementation ").count(), 3);
}
#[test]
fn blind_choice() {
    let f = Fixture::new(COMPETE, "");
    f.publish();
    assert!(f.read("model").contains("choice read-only"))
}
#[test]
fn dag_recovery_skips_completed_items() {
    let f = Fixture::new(
        "[workflow.blueprint]\nenabled=true\n[workflow.knowledge]\nenabled=true",
        "",
    );
    f.write("b-fail", "");
    let first = f.go();
    f.expect(JOB, "pending");
    assert!(f
        .db
        .entries(1)
        .unwrap()
        .iter()
        .any(|e| e["item"] == "a" && e["phase"] == "accepted"));
    fs::remove_file(f.at("b-fail")).unwrap();
    f.wake();
    f.tick();
    f.expect(JOB, "completed");
    assert_eq!(
        first["payload"]["run_id"],
        f.status(JOB)["payload"]["run_id"]
    );
    assert_eq!(f.read("model").matches("implementation ").count(), 3);
    assert_eq!(f.read("model").matches("blueprint ").count(), 1);
    assert_eq!(f.db.lessons("org/repo", "maintenance", 0).unwrap().len(), 2);
    assert!(f
        .db
        .lessons("other/repo", "maintenance", 0)
        .unwrap()
        .is_empty());
}
#[test]
fn retry_pauses_on_policy_drift() {
    let f = Fixture::new("[workflow.blueprint]\nenabled=true", "");
    f.write("b-fail", "");
    f.go();
    f.expect(JOB, "pending");
    f.write(
        "config.toml",
        &f.read("config.toml")
            .replace("max_iterations=3", "max_iterations=4"),
    );
    f.wake();
    f.tick();
    f.expect(JOB, "needs_input");
}
#[test]
fn repair_and_replan() {
    let f = Fixture::new("[workflow.looper]\nenabled=true", "");
    f.write("fail", "");
    f.go();
    f.expect(JOB, "needs_input");
    assert_eq!(f.read("model").matches("replan read-only").count(), 1);
    assert_eq!(f.read("checks").lines().count(), 3);
    assert_eq!(f.read("model").matches("verify ").count(), 0);
}

#[test]
fn perfit_binding_drives_issue_repair_and_keeps_candidate_memory_local() {
    let f = Fixture::new("", "[repositories.rsi]\ntenant=\"org\"\nproject=\"repo\"");
    let bind: V = serde_json::from_str(&f.run(&[
        "rsi",
        "init",
        "--baseline",
        "baseline",
        "--epoch",
        "test-install",
    ]))
    .unwrap();
    assert_eq!(bind["profile"], "ctoloop-repair/v1");
    f.write("fail", "");
    let job = f.go();
    f.expect(JOB, "needs_input");
    assert_eq!(f.read("model").matches("replan read-only").count(), 1);
    assert_eq!(f.read("checks").lines().count(), 3);
    let run = job["payload"]["run_id"].as_i64().unwrap();
    let pinned: V = f.db.conn().unwrap().query_row(
        "SELECT json_object('version',version,'policy',json(policy)) FROM rsi_routes WHERE run_id=?",
        [run], |row| row.get(0),
    ).unwrap();
    assert_eq!(pinned["version"], "baseline");
    assert_eq!(pinned["policy"]["max_iterations"], 3);
    assert!(f
        .db
        .lessons("org/repo", "maintenance", 0)
        .unwrap()
        .is_empty());
}

#[test]
fn perfit_canary_pins_policy_and_reconciles_a_draft_after_expiration() {
    use ctoloop_rust::{config::Config, process::hash, rsi};

    let f = Fixture::new("", "[repositories.rsi]\ntenant=\"org\"\nproject=\"repo\"");
    let cfg = Config::load(&f.at("config.toml")).unwrap();
    let repo = cfg.repo(None).unwrap();
    let epoch = (0..)
        .map(|i| format!("test-{i}"))
        .find(|epoch| {
            let key = hash(format!("org/repo/{epoch}/7"));
            u64::from_str_radix(&key[..16], 16).unwrap() % 100 < 25
        })
        .unwrap();
    rsi::initialize(&f.db, repo, &cfg, "baseline", &epoch).unwrap();
    let mut job = json!({
        "schema":"perfit-rsi-job/v1","tenant":"org","project":"repo",
        "profile":rsi::PROFILE,"epoch":epoch,"simulated":false,
        "job_id":"freeze-1","action":"freeze","round":1,"reserved_units":0,
        "baseline":"baseline","candidate":{"version":"candidate","parent":"baseline",
            "patch":{"max_iterations":2,"replan_after_stalls":1}}
    });
    rsi::dispatch(&f.db, repo, &job).unwrap();
    job["job_id"] = json!("activate-1");
    job["action"] = json!("canary");
    job["canary_percent"] = json!(25);
    job["window_seconds"] = json!(600);
    job["approval"] = json!({"decision":"approve","binding":"approval-1"});
    let receipt = rsi::dispatch(&f.db, repo, &job).unwrap();
    assert_eq!(receipt["canary"], "candidate");
    assert_eq!(rsi::dispatch(&f.db, repo, &job).unwrap(), receipt);
    job["worker_fence"] = json!(5);
    assert_eq!(rsi::dispatch(&f.db, repo, &job).unwrap(), receipt);
    job["worker_fence"] = json!(4);
    assert!(rsi::dispatch(&f.db, repo, &job)
        .unwrap_err()
        .to_string()
        .contains("stale PERFITRSI worker fence"));
    f.write("crash-after-pr", "");
    let delivery = f.go();
    f.expect(JOB, "pending");
    assert!(f.read("log").contains("--draft"));
    let run = delivery["payload"]["run_id"].as_i64().unwrap();
    let sql = f.db.conn().unwrap();
    let (version, round): (String, i64) = sql
        .query_row(
            "SELECT version,round FROM rsi_routes WHERE run_id=?",
            [run],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!((version.as_str(), round), ("candidate", 1));
    sql.execute("UPDATE rsi_binding SET expires=0", []).unwrap();
    assert_eq!(rsi::status(&f.db, repo).unwrap()["canary_percent"], 0);
    f.wake();
    f.tick();
    f.expect(JOB, "completed");
    assert_eq!(f.read("log").matches("pr create").count(), 1);
}
#[test]
fn recovery_creates_missing_pr() {
    let f = Fixture::new("", "");
    f.write(
        "verify-result",
        &json!({
            "verdict": "pass",
            "summary": "decision",
            "criteria": [{"criterion": "Works", "status": "satisfied", "evidence": "PRIVATE_EVIDENCE"}],
            "findings": [],
            "verification_gaps": ["Concurrent clients were not exercised."],
            "rollback_risks": ["Older clients may need manual reconfiguration.\n@reviewer"]
        })
        .to_string(),
    );
    f.write("create-fail", "");
    f.go();
    f.expect(JOB, "pending");
    let job = f.status(JOB);
    assert_eq!(job["payload"]["delivery_phase"], "pushed");
    let body = f.read("pr-body");
    assert!(body.contains(&format!(
        "Validated commit `{}`",
        job["payload"]["commit_sha"].as_str().unwrap()
    )));
    assert!(body.contains("## Acceptance criteria\n\n- Works"));
    assert!(body.contains("## Checks run\n\n- tests: passed"));
    assert_eq!(body.matches("- tests: passed").count(), 1);
    assert!(body.contains("## Verification gaps\n\n- Concurrent clients were not exercised."));
    assert!(body.contains(
        "## Rollback risks\n\n- Older clients may need manual reconfiguration. ＠reviewer"
    ));
    assert!(!body.contains("PRIVATE_EVIDENCE"));
    assert!(!body.contains("SCORE:"));
    let run = job["payload"]["run_id"].as_i64().unwrap();
    f.db.record(
        run,
        "other",
        "receipt",
        json!({"stage":"acceptance","name":"unpublished-check","tree":"other","exit_code":0}),
    )
    .unwrap();
    fs::remove_file(f.at("create-fail")).unwrap();
    f.wake();
    f.tick();
    f.expect(JOB, "completed");
    assert_eq!(f.read("model").matches("implementation ").count(), 1);
    assert_eq!(f.read("model").matches("verify ").count(), 1);
    assert_eq!(f.read("pr-body"), body);
    assert!(f.run(&["history"]).contains("pr-open"));
}
#[test]
fn recovery_after_pr_creation_is_idempotent() {
    let f = Fixture::new("", "");
    f.write("crash-after-pr", "");
    f.go();
    f.expect(JOB, "pending");
    f.wake();
    f.tick();
    f.expect(JOB, "completed");
    assert_eq!(f.read("log").matches("pr create").count(), 1);
    assert!(f.run(&["history"]).contains("pr-open"));
}
#[test]
fn production_retry_after_health_failure() {
    let f=Fixture::new("[workflow.production]\ndurable_update=true\nverify_after_update=true\n[workflow.runtime]\nmax_execution_attempts=1",r#"
production_path="prod"
[[repositories.production_commands]]
name="build"
argv=["check","build"]
[[repositories.health_checks]]
name="health"
argv=["check","health"]"#);
    git(f.dir.path(), &["clone", "remote.git", "prod"]).unwrap();
    f.publish();
    f.write("repo/merged", "done");
    for args in [
        vec!["add", "."],
        vec!["commit", "-m", "merge"],
        vec!["push", "origin", "main"],
    ] {
        git(&f.at("repo"), &args).unwrap();
    }
    f.write(
        "lifecycle",
        r#"{"state":"MERGED","headRefOid":"abc","baseRefName":"main"}"#,
    );
    f.tick();
    f.expect(UPDATE, "pending");
    f.write("unhealthy", "");
    f.tick();
    f.expect(UPDATE, "failed");
    assert_eq!(f.read("prod/merged"), "done");
    assert_eq!(f.status(UPDATE)["payload"]["commands_done"], 1);
    fs::remove_file(f.at("unhealthy")).unwrap();
    f.run(&["retry-production", "--id", UPDATE]);
    f.tick();
    f.expect(UPDATE, "completed");
    assert!(f.run(&["history"]).contains("production-updated"));
    assert_eq!(f.read("checks").matches("build").count(), 1);
    assert_eq!(f.read("checks").matches("health").count(), 2);
}
#[test]
fn gstack_implementation_stage() {
    let f = Fixture::new(
        "[gstack]\nenabled=true\nskill_root=\"skills\"\nimplementation_skills=[\"review\"]",
        "",
    );
    fs::create_dir_all(f.at("skills/gstack-review")).unwrap();
    f.write("skills/gstack-review/SKILL.md", "Review only");
    f.publish();
    assert!(f.read("model").contains("stage workspace-write"));
    let skills: V =
        f.db.conn()
            .unwrap()
            .query_row(
                "SELECT skills FROM execution_results WHERE task_name='stage' AND backend='gstack'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(skills, json!(["review"]));
}
#[test]
fn gstack_missing_guidance_records_fallback() {
    let f = Fixture::new("[gstack]\nenabled=true\nskill_root='skills'", "");
    f.run(&["review-pr", "--pr", "8"]);
    let result:String=f.db.conn().unwrap().query_row("SELECT backend FROM execution_results WHERE task_name='review' AND requested_backend='gstack'",[],|r| r.get(0)).unwrap();
    assert_eq!(result, "codex");
}
#[test]
fn gstack_failure_retries_plain_review_and_discards_partial_stage_edits() {
    let f = Fixture::new(
        "[gstack]\nenabled=true\nskill_root='skills'\nimplementation_skills=['review']",
        "",
    );
    fs::create_dir_all(f.at("skills/gstack-review")).unwrap();
    f.write("skills/gstack-review/SKILL.md", "Review only");
    f.write("gstack-fails", "");
    assert!(f
        .run(&["review-pr", "--pr", "8", "--json"])
        .contains("approve"));
    let connection = f.db.conn().unwrap();
    let results = connection.prepare(
        "SELECT backend || ':' || status FROM execution_results WHERE task_name='review' ORDER BY id",
    ).unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap()
        .collect::<rusqlite::Result<Vec<_>>>().unwrap();
    assert_eq!(results, ["gstack:failed", "codex:completed"]);
    let delivery = f.publish();
    let revision = delivery["payload"]["commit_sha"].as_str().unwrap();
    assert_eq!(
        git(&f.at("remote.git"), &["show", &format!("{revision}:score")]).unwrap(),
        "1"
    );
    assert!(!git(
        &f.at("remote.git"),
        &["ls-tree", "-r", "--name-only", revision]
    )
    .unwrap()
    .contains("failed-stage-file"));
    assert!(f
        .run(&[
            "history",
            "--run-id",
            &delivery["payload"]["run_id"].to_string()
        ])
        .contains("fallback"));
}

#[test]
fn gstack_needs_input_still_pauses_with_fallback_enabled() {
    let f = Fixture::new(
        "[gstack]\nenabled=true\nskill_root='skills'\nimplementation_skills=['review']",
        "",
    );
    fs::create_dir_all(f.at("skills/gstack-review")).unwrap();
    f.write("skills/gstack-review/SKILL.md", "Review only");
    f.write("gstack-input", "");
    f.go();
    f.expect(JOB, "needs_input");
    assert!(f.status(JOB)["last_error"]
        .as_str()
        .unwrap()
        .contains("Product decision"));
    assert!(!f.at("pr").exists());
}
#[test]
fn reports_never_publish_by_default() {
    let f = Fixture::new("", "");
    assert!(f
        .run(&["review-pr", "--pr", "8", "--json"])
        .contains("approve"));
    assert!(f
        .run(&["diagnose-ci", "--pr", "8", "--json"])
        .contains("code_failure"));
    assert!(!f.read("log").contains("pr comment"));
    f.run(&["diagnose-ci", "--pr", "8", "--run-id", "42", "--publish"]);
    assert_eq!(f.read("log").matches("pr comment").count(), 1)
}
#[test]
fn incompatible_cli_blocks_bootstrap_before_label_edits() {
    let f = Fixture::new("", "");
    f.write("old-cli", "");
    let out = f.command().arg("bootstrap").output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Codex CLI lacks"));
    assert!(!f.read("log").contains("label create"));
}
#[test]
fn doctor_and_bootstrap() {
    let f = Fixture::new("", "");
    f.run(&["doctor"]);
    assert!(!f.read("log").contains("label create"));
    f.run(&["bootstrap"]);
    assert_eq!(f.read("log").matches("label create").count(), 4);
}
#[test]
fn legacy_without_runtime() {
    let f = Fixture::new("", "");
    f.write(
        "config.toml",
        &f.read("config.toml")
            .replace("enabled=true", "enabled=false")
            .replace("frozen_paths=[\"protected\"]", ""),
    );
    f.run(&["once"]);
    assert!(f.at("pr").exists());
    assert!(!f.read("model").contains("verify "));
    let body = f.read("pr-body");
    assert!(body.contains("## Checks run\n\n- tests: passed"));
    assert!(body.contains("## Verification gaps\n\nNo independent assessment was recorded"));
    assert!(body.contains("## Rollback risks\n\nNo independent assessment was recorded"));
}
#[test]
fn disabled_audit_stops_explicitly() {
    let f = Fixture::new("", "");
    let mut issue: V = serde_json::from_str(&f.read("issue")).unwrap();
    issue["labels"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"security:audit"}));
    f.write("issue", &issue.to_string());
    f.go();
    f.expect(JOB, "needs_input");
    assert!(f.read("model").is_empty());
    assert_eq!(
        f.status(JOB)["last_error"],
        "needs_input: security-audit issue routing is disabled"
    );
}
fn commit_all(f: &Fixture, push: bool) {
    git(&f.at("repo"), &["add", "-A"]).unwrap();
    git(&f.at("repo"), &["commit", "-m", "security fixtures"]).unwrap();
    if push {
        git(&f.at("repo"), &["push", "origin", "main"]).unwrap();
    }
}

#[test]
fn pr_supply_chain_reports_only_new_findings_from_pinned_changes() {
    let f = Fixture::new("", "");
    let checkout = f.at("repo");
    let old = json!({
        "lockfileVersion": 3,
        "packages": {"node_modules/old": {"resolved": "http://example.invalid/old.tgz"}}
    });
    f.write("repo/package-lock.json", &old.to_string());
    f.write("repo/npm-shrinkwrap.json", &old.to_string());
    commit_all(&f, false);
    let common = git(&checkout, &["rev-parse", "HEAD"]).unwrap();
    git(&checkout, &["branch", "topic"]).unwrap();
    f.write("repo/package-lock.json", "invalid lockfile on base only");
    commit_all(&f, true);
    let base = git(&checkout, &["rev-parse", "HEAD"]).unwrap();
    git(&checkout, &["checkout", "topic"]).unwrap();
    let mut new = old;
    new["packages"]["node_modules/new"] = json!({"resolved": "https://example.invalid/new.tgz"});
    f.write("repo/package-lock.json", &new.to_string());
    fs::create_dir(f.at("repo/nested")).unwrap();
    fs::rename(
        f.at("repo/npm-shrinkwrap.json"),
        f.at("repo/nested/npm-shrinkwrap.json"),
    )
    .unwrap();
    commit_all(&f, false);
    let head = git(&checkout, &["rev-parse", "HEAD"]).unwrap();
    git(&checkout, &["push", "origin", "HEAD:refs/pull/8/head"]).unwrap();
    let pr = json!({"number":8,"baseRefName":"main","baseRefOid":base,"headRefOid":head});
    f.write("lifecycle", &pr.to_string());
    f.write("repo/package-lock.json", "uncommitted local work");
    let args = ["review-pr", "--pr", "8", "--cloudflare-supply-chain"];
    let result: V = serde_json::from_str(&f.run(&[args.as_slice(), &["--json"]].concat())).unwrap();
    assert_eq!(result["verdict"], "approve");
    assert_eq!(
        result["cloudflare_supply_chain"],
        json!({
            "merge_base": common,
            "head_sha": head,
            "lockfiles_checked": 2,
            "findings": [{
                "rule": "npm-dependency-missing-integrity",
                "location": "package-lock.json",
                "package": "node_modules/new",
                "version": null
            }]
        })
    );
    assert_eq!(f.read("repo/package-lock.json"), "uncommitted local work");
    assert_eq!(git(&checkout, &["rev-parse", "HEAD"]).unwrap(), head);
    assert!(!f.read("log").contains("pr diff"));
    assert!(!f.read("log").contains("pr comment"));

    let published = f.run(&[args.as_slice(), &["--publish"]].concat());
    assert!(published.contains("npm-dependency-missing-integrity"));
    let log = f.read("log");
    assert_eq!(log.matches("pr comment").count(), 1);
    assert!(log.contains("checks found 1 new issue(s) in 2 changed lockfile(s)"));
    assert!(!log.contains("example.invalid"));

    let mut updated = pr;
    updated["headRefOid"] = json!(base);
    f.write("updated-pr", &updated.to_string());
    let failure = f.command().args(args).arg("--publish").output().unwrap();
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr).contains("changed during review"));
    assert_eq!(f.read("log").matches("pr comment").count(), 1);

    f.write("lifecycle", &updated.to_string());
    let before = f.read("model");
    let failure = f.command().args(args).output().unwrap();
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr).contains("changed during fetch"));
    assert_eq!(f.read("model"), before);
}

#[test]
fn audit_reads_selected_commit_and_redacts_key_material() {
    let f = Fixture::new("", "");
    f.write(
        "repo/example.txt",
        &format!(
            "-----BEGIN {}-----\ndummy-block-content\n",
            "OPENSSH PRIVATE KEY"
        ),
    );
    f.write("repo/.env.local", "dummy-value");
    f.write("repo/.env.example", "example");
    commit_all(&f, false);
    f.write("repo/example.txt", "clean working tree version");
    let out = f
        .command()
        .args(["security-audit", "--profile", "quick", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let raw = String::from_utf8(out.stdout).unwrap();
    assert!(!raw.contains("dummy-block-content") && !raw.contains("dummy-value"));
    let report: V = serde_json::from_str(&raw).unwrap();
    let findings = report["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2);
    assert!(findings
        .iter()
        .any(|x| x["rule"] == "private-key-marker" && x["location"] == "example.txt"));
    assert!(findings
        .iter()
        .any(|x| x["rule"] == "tracked-credential-path" && x["location"] == ".env.local"));
    assert!(f
        .run(&[
            "security-audit",
            "--profile",
            "quick",
            "--scope",
            ".env.example"
        ])
        .contains("No findings"));
    assert!(!f.at("log").exists());
}

#[test]
fn audit_flags_a_rust_project_without_a_tracked_lockfile() {
    let f = Fixture::new("", "");
    f.write("repo/Cargo.toml", "[workspace]");
    commit_all(&f, false);
    let out = f
        .command()
        .args(["security-audit", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let report: V = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["findings"][0]["rule"], "missing-lockfile");
}

#[test]
fn audit_rejects_an_unmatched_scope() {
    let f = Fixture::new("", "");
    let out = f
        .command()
        .args(["security-audit", "--scope", "src"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("scope does not match"));
}

#[test]
fn audit_issue_records_artifacts_and_posts_summary_without_coding() {
    let f = Fixture::new("[security_audit]\nenabled=true", "");
    let mut issue: V = serde_json::from_str(&f.read("issue")).unwrap();
    issue["labels"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"security:audit"}));
    f.write("issue", &issue.to_string());
    f.go();
    f.expect(JOB, "completed");
    let report =
        f.db.report(f.status(JOB)["payload"]["run_id"].as_i64().unwrap())
            .unwrap();
    assert_eq!(report["entries"][0]["phase"], "security-audit");
    let data = &report["entries"][0]["data"];
    let artifacts = Path::new(data["artifacts"].as_str().unwrap());
    let coverage: V =
        serde_json::from_slice(&fs::read(artifacts.join("coverage-ledger.json")).unwrap()).unwrap();
    assert_eq!(coverage["revision"], data["revision"]);
    assert!(artifacts.join("findings.json").is_file());
    assert!(artifacts.join("REPORT.md").is_file());
    assert!(!f.read("log").contains("pr create"));
    assert!(f.read("log").contains("Local security checks completed"));
    assert!(f.read("model").is_empty());
}

#[test]
fn audit_recovers_a_posted_summary_after_a_lost_response() {
    let f = Fixture::new("[security_audit]\nenabled=true", "");
    let mut issue: V = serde_json::from_str(&f.read("issue")).unwrap();
    issue["labels"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"security:audit"}));
    f.write("issue", &issue.to_string());
    f.write("lose-audit-comment-response", "");
    f.go();
    f.expect(JOB, "pending");
    let state = f.status(JOB);
    let id = state["payload"]["run_id"].as_i64().unwrap();
    let body = state["payload"]["audit_summary"]["body"].as_str().unwrap();
    issue["comments"] = json!([{"author":{"login":"test-user"},"body":format!("{body}\n\n<!-- ctoloop-audit:{id} -->")}]);
    f.write("issue", &issue.to_string());
    f.wake();
    f.tick();
    f.expect(JOB, "completed");
    assert_eq!(
        f.read("log")
            .matches("Local security checks completed")
            .count(),
        1
    );
    assert_eq!(
        f.db.report(id).unwrap()["entries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn static_audit_reports_committed_diagnostic_logging_in_a_scoped_config() {
    let f = Fixture::new("", "");
    fs::create_dir(f.at("repo/.cargo")).unwrap();
    f.write("repo/.cargo/config.toml", "[http]\ndebug = true\n");
    commit_all(&f, false);
    f.write("repo/.cargo/config.toml", "[http]\ndebug = false\n");
    let out = f
        .command()
        .args(["security-audit", "--scope", ".cargo/", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let result: V = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["findings"][0]["rule"], "cargo-http-debug-enabled");
    assert_eq!(result["coverage"][2]["paths_checked"], 1);
}

#[test]
fn cloudflare_supply_chain_checks_committed_dependencies_without_printing_urls() {
    let f = Fixture::new("", "");
    fs::create_dir(f.at("repo/web")).unwrap();
    let path = "repo/web/package-lock.json";
    f.write(path, &json!({
        "lockfileVersion":3,
        "packages":{
            "":{},
            "node_modules/http-download":{"resolved":"http://registry.invalid/pkg.tgz?note=fixture-only"},
            "node_modules/git-dependency":{"resolved":"git+https://git.invalid/org/repo.git#main"},
            "node_modules/pinned":{"resolved":format!("git+https://git.invalid/org/repo.git#{}", "a".repeat(40))},
            "node_modules/integrity-present":{"resolved":"https://registry.invalid/pkg.tgz","integrity":"sha512-recorded"},
            "node_modules/linked":{"link":true,"resolved":"packages/linked"},
        }
    }).to_string());
    commit_all(&f, false);
    f.write(
        path,
        &json!({"lockfileVersion":3,"packages":{}}).to_string(),
    );
    let args = [
        "security-audit",
        "--profile",
        "quick",
        "--scope",
        "web/",
        "--json",
    ];
    assert!(f.run(&args).contains("\"findings\": []"));
    let out = f
        .command()
        .args(args)
        .arg("--cloudflare-supply-chain")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let output = String::from_utf8(out.stdout).unwrap();
    assert!(!output.contains("registry.invalid") && !output.contains("fixture-only"));
    let report: V = serde_json::from_str(&output).unwrap();
    assert_eq!(report["findings"].as_array().unwrap().len(), 3);
    assert_eq!(report["coverage"][4]["paths_checked"], 1);
    assert_eq!(report["coverage"][4]["findings"], 3);
    for rule in [
        "npm-dependency-uses-http",
        "npm-dependency-missing-integrity",
        "npm-git-dependency-not-pinned",
    ] {
        assert!(report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["rule"] == rule));
    }
    assert!(!f.at("model").exists());
    assert!(!f.at("log").exists());
}

#[test]
fn cloudflare_supply_chain_reads_nested_legacy_shrinkwrap_dependencies() {
    let f = Fixture::new("[security_audit]\ncloudflare_supply_chain=true", "");
    f.write(
        "repo/npm-shrinkwrap.json",
        &json!({
            "lockfileVersion":1,
            "dependencies":{
                "local":{"version":"file:packages/local","dependencies":{
                    "registry":{"version":"1.0.0","resolved":"https://registry.invalid/archive.tgz"}
                }}
            }
        })
        .to_string(),
    );
    commit_all(&f, false);
    let out = f
        .command()
        .args(["security-audit", "--profile", "quick", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let report: V = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        report["findings"][0]["package"],
        "node_modules/local/node_modules/registry"
    );
    assert_eq!(
        report["findings"][0]["rule"],
        "npm-dependency-missing-integrity"
    );
}

fn cloudflare_bundle(f: &Fixture, metadata: V) {
    fs::create_dir(f.at("cloudflare-run")).unwrap();
    fs::create_dir(f.at("cloudflare-skill")).unwrap();
    f.write("cloudflare-run/run-metadata.json", &metadata.to_string());
    f.write(
        "cloudflare-run/coverage-ledger.json",
        r#"[{"status":"covered"},{"status":"deferred"}]"#,
    );
    f.write(
        "cloudflare-run/findings.json",
        r#"[{"verdict":"confirmed","description":"local-only review notes"},{"verdict":"needs_validation"}]"#,
    );
    for artifact in [
        "architecture.md",
        "REPORT.md",
        "FINDINGS-DETAIL.md",
        "NEEDS-VALIDATION.md",
    ] {
        f.write(
            &format!("cloudflare-run/{artifact}"),
            "local-only review notes",
        );
    }
    for file in [
        "validate-coverage-ledger.cjs",
        "validate-findings.cjs",
        "report-schema.json",
    ] {
        f.write(&format!("cloudflare-skill/{file}"), "{}");
    }
    f.write(
        "bin/node",
        r#"#!/usr/bin/env bash
set -eu
[[ -z "${GH_TOKEN+x}" && -z "${NODE_OPTIONS+x}" ]]
case "${1##*/}:${2##*/}" in
  validate-coverage-ledger.cjs:coverage-ledger.json|validate-findings.cjs:findings.json) ;;
  *) exit 2 ;;
esac
[[ -f "$1" && -f "$2" && -f "${1%/*}/report-schema.json" ]]
[[ "$PWD" == "${2%/*}" ]]
if [[ -s "$2" && "$(cat "$2")" != invalid ]]; then exit 0; fi
echo "local-only validator details" >&2
exit 3
"#,
    );
    fs::set_permissions(f.at("bin/node"), fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn cloudflare_import_records_validated_aggregate_evidence_once() {
    let f = Fixture::new("[security_audit]\nskill_root='cloudflare-skill'", "");
    let sha = git(&f.at("repo"), &["rev-parse", "HEAD"]).unwrap();
    cloudflare_bundle(
        &f,
        json!({
            "target":"/deleted-snapshot", "repository":"org/repo", "source_ref":sha,
            "profile":"standard", "run_status":"complete",
        }),
    );
    let args = [
        "security-audit-import",
        "--directory",
        "cloudflare-run",
        "--issue",
        "7",
        "--json",
    ];
    let import = f.run(&args);
    assert!(!import.contains("local-only"));
    let summary: V = serde_json::from_str(&import).unwrap();
    let run_id = summary["run_id"].as_i64().unwrap();
    assert_eq!(summary["summary"]["source_ref"], sha);
    assert_eq!(summary["summary"]["findings"]["confirmed"], 1);
    assert_eq!(summary["summary"]["findings"]["needs_validation"], 1);
    assert_eq!(summary["summary"]["coverage"]["deferred"], 1);
    assert_eq!(summary["summary"]["artifact_schema_validated"], true);
    assert_eq!(f.run(&args), import);
    let evidence = f.run(&["evidence", "--run-id", &run_id.to_string()]);
    assert!(evidence.contains("cloudflare-audit-import"));
    assert!(!evidence.contains("local-only"));
    assert!(f.run(&["history"]).contains("\taudit-imported\t"));
    assert!(!f.at("model").exists());
    assert!(!f.at("log").exists());
}

#[test]
fn cloudflare_import_rejects_wrong_revisions_unsafe_files_and_invalid_artifacts() {
    let f = Fixture::new("[security_audit]\nskill_root='cloudflare-skill'", "");
    let sha = git(&f.at("repo"), &["rev-parse", "HEAD"]).unwrap();
    let mut metadata = json!({
        "target":"/deleted-snapshot", "source_ref":"other-commit",
        "profile":"standard", "run_status":"incomplete", "incomplete_reason":"local-only review notes",
    });
    cloudflare_bundle(&f, metadata.clone());
    let rejects = |message: &str| {
        let out = f
            .command()
            .args(["security-audit-import", "--directory", "cloudflare-run"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(message), "{stderr}");
        assert!(!stderr.contains("local-only"));
        assert!(f.run(&["history"]).is_empty());
    };
    rejects("source_ref differs");
    metadata["source_ref"] = json!(sha);
    f.write("cloudflare-run/run-metadata.json", &metadata.to_string());
    fs::rename(f.at("cloudflare-run/REPORT.md"), f.at("other-report")).unwrap();
    std::os::unix::fs::symlink(f.at("other-report"), f.at("cloudflare-run/REPORT.md")).unwrap();
    rejects("could not open REPORT.md as a regular file");
    fs::remove_file(f.at("cloudflare-run/REPORT.md")).unwrap();
    fs::rename(f.at("other-report"), f.at("cloudflare-run/REPORT.md")).unwrap();
    f.write("cloudflare-run/findings.json", "invalid");
    rejects("Cloudflare validation failed for findings.json");
    f.write("cloudflare-run/findings.json", "[]");
    f.run(&["security-audit-import", "--directory", "cloudflare-run"]);
    assert!(f
        .run(&["history"])
        .contains("\taudit-imported-incomplete\t"));
}

const CSO: &str = "[gstack]\nenabled=true\nimplementation_skills=['cso']";
const TEST_LOCK: &str = "version = 4\n[[package]]\nname = \"fixture\"\nversion = \"0.0.0\"\n";

#[test]
fn cso_records_a_clean_report_and_permits_publication() {
    let f = Fixture::new(CSO, "");
    let job = f.publish();
    let evidence =
        f.db.report(job["payload"]["run_id"].as_i64().unwrap())
            .unwrap();
    let report = evidence["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["phase"] == "cso")
        .unwrap();
    assert_eq!(report["data"]["revision"], job["payload"]["commit_sha"]);
    assert!(f.read("pr-body").contains("- cso static audit: passed"));
    assert!(!f.read("model").contains("stage "));
}

#[test]
fn cso_blocks_push_if_the_dependency_check_reports_an_advisory() {
    let f = Fixture::new(&format!("{CSO}\n[security_audit]\nadvisory_db='repo'"), "");
    f.write("repo/Cargo.lock", TEST_LOCK);
    commit_all(&f, true);
    f.write("rustsec-finding", "");
    f.go();
    f.expect(JOB, "needs_input");
    let job = f.status(JOB);
    let report =
        f.db.report(job["payload"]["run_id"].as_i64().unwrap())
            .unwrap();
    let cso = report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["phase"] == "cso")
        .unwrap();
    assert_eq!(cso["data"]["findings"][0]["rule"], "rustsec-advisory");
    assert!(!f.at("pr").exists());
    assert!(git(&f.at("remote.git"), &["branch", "--list", "codex/*"])
        .unwrap()
        .is_empty());
}

#[test]
fn cso_pauses_when_the_dependency_report_is_unavailable() {
    let f = Fixture::new(&format!("{CSO}\n[security_audit]\nadvisory_db='repo'"), "");
    f.write("repo/Cargo.lock", TEST_LOCK);
    commit_all(&f, true);
    f.write("rustsec-error", "");
    f.go();
    f.expect(JOB, "needs_input");
    assert!(f.status(JOB)["last_error"]
        .as_str()
        .unwrap()
        .contains("complete JSON report"));
    assert!(!f.at("pr").exists());
}

#[test]
fn audit_rejects_advisory_for_a_package_absent_from_the_lockfile() {
    let f = Fixture::new("[security_audit]\nadvisory_db='repo'", "");
    f.write("repo/Cargo.lock", TEST_LOCK);
    commit_all(&f, false);
    f.write("rustsec-finding", "");
    f.write("rustsec-wrong-package", "");
    let out = f
        .command()
        .args(["security-audit", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("package absent from Cargo.lock"));
}
macro_rules! stops{($($name:ident:$file:literal,$options:literal;)+)=>{$(#[test]fn $name(){let f=Fixture::new($options,"");f.write($file,"");f.go();f.expect(JOB,"needs_input");assert!(!f.at("pr").exists());assert!(f.read("log").contains("CTOLoop stopped"));})+}}
stops! {
frozen_file:"protected","";
validator_changed_file:"mutate","";
no_diff:"no-change","";
failed_review:"reject","";
needs_product_decision:"input","";
missing_token_usage:"no-usage","[workflow.budget]\nmax_tokens_per_issue=100";
call_limit:"unused","[workflow.budget]\nmax_agent_calls_per_issue=2";
token_limit:"unused","[workflow.budget]\nmax_tokens_per_issue=9";
}

fn kill_during_pr_creation(f: &Fixture) {
    f.write("hold", "");
    f.run(&["once"]);
    let mut worker = f.command().args(["drain", "--limit", "1"]).spawn().unwrap();
    for _ in 0..400 {
        if f.at("creating").exists() || worker.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    worker.kill().unwrap();
    let exit = worker.wait().unwrap();
    fs::remove_file(f.at("hold")).unwrap();
    assert!(
        !exit.success() && f.at("creating").exists(),
        "{}",
        f.read("log")
    );
    f.expect(JOB, "running");
    assert_eq!(f.status(JOB)["payload"]["delivery_phase"], "pushed");
    f.db.conn()
        .unwrap()
        .execute(
            "UPDATE durable_workflows SET lease_expires_at='' WHERE id=?",
            [JOB],
        )
        .unwrap();
}
#[test]
fn restart_after_sigkill_during_pr_creation() {
    let f = Fixture::new("", "");
    kill_during_pr_creation(&f);
    f.tick();
    f.expect(JOB, "completed");
    assert_eq!(f.status(JOB)["recovery_attempts"], 1);
    assert_eq!(f.read("model").matches("implementation ").count(), 1);
    assert!(f.at("pr").exists());
    assert_eq!(f.at("work").read_dir().unwrap().count(), 0);
}
#[test]
fn exhausted_recovery_cleans_up_and_retries_from_the_pushed_checkpoint() {
    let f = Fixture::new("[workflow.runtime]\nmax_recovery_attempts=0", "");
    kill_during_pr_creation(&f);
    let saved = f.status(JOB)["payload"].clone();
    f.write(
        "issue",
        &f.read("issue").replace("agent:ready", "agent:working"),
    );
    f.tick();
    f.expect(JOB, "failed");
    f.expect("cleanup:issue:org/repo:7:1", "completed");
    assert!(f.run(&["history"]).contains("\tfailed\t"));
    assert_eq!(f.at("work").read_dir().unwrap().count(), 0);
    assert!(f
        .read("log")
        .contains("issue edit 7 --add-label agent:failed --remove-label agent:working"));

    f.write(
        "issue",
        &f.read("issue").replace("agent:working", "agent:failed"),
    );
    f.run(&["retry-issue", "--id", JOB]);
    f.tick();
    f.expect(JOB, "completed");
    let resumed = &f.status(JOB)["payload"];
    assert_eq!(resumed["run_id"], saved["run_id"]);
    assert_eq!(resumed["commit_sha"], saved["commit_sha"]);
    assert_eq!(f.read("model").matches("implementation ").count(), 1);
    assert!(f.read("log").contains("issue edit 7 --add-label agent:pr-open --remove-label agent:working --remove-label agent:failed"));
}
#[test]
fn script_watch_starts_once_and_stops() {
    let f = Fixture::new("", "");
    f.write("empty", "");
    let first = f.script("start.sh", &[]);
    let second = f.script("start.sh", &[]);
    f.script("stop.sh", &[]);
    assert!(first.contains("Started") && second.contains("Already running"));
    assert!(!f.at("state/ctoloop.pid").exists());
    assert!(f.read("log").contains("api repos/org/repo/issues"));
}

#[test]
fn stop_script_uses_the_configured_systemd_unit_without_a_pid_file() {
    let f = Fixture::new("", "");
    fs::copy("stop.sh", f.at("stop.sh")).unwrap();
    f.write(
        "bin/systemctl",
        "#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >> \"$FIX/systemd-calls\"\n",
    );
    fs::set_permissions(f.at("bin/systemctl"), fs::Permissions::from_mode(0o755)).unwrap();
    let out = f
        .program("bash")
        .arg("stop.sh")
        .env("CTOLOOP_SYSTEMD_UNIT", "custom-ctoloop.service")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        f.read("systemd-calls"),
        "is-active --quiet -- custom-ctoloop.service\nstop -- custom-ctoloop.service\n"
    );
}
#[test]
fn script_auth_lists_repositories_without_login() {
    let f = Fixture::new("", "");
    assert!(f.script("auth.sh", &["--list"]).contains("org/repo"));
    assert!(!f.at("log").exists());
}
#[test]
fn manual_update_copies_tracked_files_and_preserves_local_files() {
    let f = Fixture::new(
        "",
        "production_path=\"prod\"\nproduction_checkout_path=\"checkout\"",
    );
    git(f.dir.path(), &["clone", "remote.git", "checkout"]).unwrap();
    fs::create_dir(f.at("prod")).unwrap();
    f.write("prod/private", "untouched");
    f.write("prod/protected", "0");
    f.write("repo/new", "hello");
    for args in [
        vec!["rm", "protected"],
        vec!["add", "."],
        vec!["commit", "-m", "change"],
        vec!["push", "origin", "main"],
    ] {
        git(&f.at("repo"), &args).unwrap();
    }
    f.script("update.sh", &["org/repo"]);
    assert_eq!(f.read("prod/new"), "hello");
    assert!(!f.at("prod/protected").exists());
    assert_eq!(f.read("prod/private"), "untouched");
    assert!(!f.at("prod/.git").exists());
}
#[test]
fn manual_update_refuses_dirty_checkout() {
    let f = Fixture::new("", "production_path=\"prod\"");
    git(f.dir.path(), &["clone", "remote.git", "prod"]).unwrap();
    f.write("prod/protected", "local");
    let out = f.command().arg("update").output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("tracked production changes"));
    assert_eq!(f.read("prod/protected"), "local");
}
#[test]
fn production_layout_changes_are_preflighted_before_copy_or_fast_forward() {
    let f = Fixture::new(
        "",
        "production_path=\"prod\"\nproduction_checkout_path=\"checkout\"",
    );
    fs::create_dir(f.at("repo/dir")).unwrap();
    f.write("repo/dir/old", "old");
    f.write("repo/to-dir", "old regular file");
    commit_all(&f, true);
    let prior = git(&f.at("repo"), &["rev-parse", "HEAD"]).unwrap();
    git(f.dir.path(), &["clone", "remote.git", "checkout"]).unwrap();
    fs::create_dir_all(f.at("prod/dir")).unwrap();
    f.write("prod/dir/old", "old");
    f.write("prod/dir/local", "local data");
    f.write("prod/to-dir", "old regular file");
    f.write("prod/protected", "0");

    git(&f.at("repo"), &["rm", "dir/old", "to-dir"]).unwrap();
    f.write("repo/dir", "new regular file");
    fs::create_dir(f.at("repo/to-dir")).unwrap();
    f.write("repo/to-dir/new", "new child");
    f.write("repo/protected", "1");
    commit_all(&f, true);

    let conflict = f.command().arg("update").output().unwrap();
    assert!(!conflict.status.success());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("untracked path"));
    assert_eq!(
        git(&f.at("checkout"), &["rev-parse", "HEAD"]).unwrap(),
        prior
    );
    assert_eq!(f.read("prod/dir/old"), "old");
    assert_eq!(f.read("prod/dir/local"), "local data");
    assert_eq!(f.read("prod/to-dir"), "old regular file");
    assert_eq!(f.read("prod/protected"), "0");

    fs::remove_file(f.at("prod/dir/local")).unwrap();
    let head = f.run(&["update"]);
    assert_ne!(head.trim(), prior);
    assert_eq!(f.read("prod/dir"), "new regular file");
    assert_eq!(f.read("prod/to-dir/new"), "new child");
    assert_eq!(f.read("prod/protected"), "1");
    assert_eq!(f.run(&["update"]), head);
}

#[test]
fn author_filter_applies_before_scheduling() {
    let f = Fixture::new("[automation]\nallowed_issue_authors=[\"bob\"]", "");
    let out = f
        .command()
        .args(["patch-issue", "--issue", "7"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(f.db.acquire().unwrap().is_none());
    assert!(!f.at("model").exists());
}
#[test]
fn polling_skips_ineligible_issues_and_fills_the_limit_from_later_pages() {
    let f = Fixture::new(
        "[github]\nmax_issues_per_poll=1\n[automation]\nallowed_issue_authors=[\"alice\"]",
        "",
    );
    let issue =
        |n, login| json!({"number":n,"user":{"login":login},"labels":[{"name":"agent:ready"}]});
    let mut first_page: Vec<_> = (100..130).map(|n| issue(n, "bob")).collect();
    first_page[0] = json!({
        "number": 100, "pull_request": {}, "user":{"login":"alice"},
        "labels":[{"name":"agent:ready"}],
    });
    f.write("issues-1", &json!(first_page).to_string());
    f.write(
        "issues-2",
        &json!([issue(7, "alice"), issue(8, "alice")]).to_string(),
    );
    assert!(f.run(&["once"]).contains("Processed 1"));
    f.expect(JOB, "pending");
    assert!(f.db.status("issue:org/repo:8").is_err());
    assert!(f.db.status("issue:org/repo:100").is_err());
    assert!(f.run(&["once"]).contains("Processed 1"));
    f.expect("issue:org/repo:8", "pending");
    assert!(f.read("log").contains("page=2"));
}
#[test]
fn explicit_issue_requires_ready_label() {
    let f = Fixture::new("", "");
    f.write("issue", &f.read("issue").replace("agent:ready", "pending"));
    assert!(!f
        .command()
        .args(["once", "--issue", "7"])
        .output()
        .unwrap()
        .status
        .success());
    assert!(f.db.acquire().unwrap().is_none());
}

fn telegram_update(id: i64, sender: i64, chat: i64, kind: &str, command: &str) -> V {
    json!({
        "update_id":id,
        "message":{"from":{"id":sender},"chat":{"id":chat,"type":kind},"text":command},
    })
}

fn telegram_private(id: i64, command: &str) -> V {
    telegram_update(id, 111, 111, "private", command)
}

fn telegram_once(f: &Fixture) {
    let out = f
        .command()
        .args(["telegram", "--once"])
        .env("CTOLOOP_TELEGRAM_BOT_TOKEN", "901:fixture_secret")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!String::from_utf8_lossy(&out.stderr).contains("fixture_secret"));
}

fn telegram_messages(f: &Fixture) -> Vec<V> {
    f.read("telegram-sent")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn telegram_reads_and_edits_only_configured_issues_from_allowed_private_users() {
    let f = Fixture::new(
        "[telegram]\nallowed_user_ids=[111]\nallow_issue_writes=true",
        "",
    );
    f.write(
        "telegram-issue",
        r#"{"number":7,"title":"Example title","body":"Example body","state":"open","comments":1}"#,
    );
    f.write("telegram-timeline", r#"[{"event":"commented","actor":{"login":"alice"},"body":"A timeline comment","created_at":"2026-01-01T00:00:00Z"}]"#);
    f.write(
        "telegram-inbox",
        &json!([
            telegram_update(1, 222, 222, "private", "/create Unauthorized"),
            telegram_update(2, 111, -233, "group", "/comment 7 Ignore this group"),
            telegram_private(3, "/repos"),
            telegram_private(4, "/issues --repo org/repo open 2"),
            telegram_private(5, "/issue@ctoloop_test_bot 7"),
            telegram_private(6, "/activity 7"),
            telegram_private(7, "/close 8"),
            telegram_private(8, "/create New issue | Body text"),
            telegram_private(9, "/comment 7 中文评论"),
            telegram_private(10, "/close 7"),
            telegram_private(11, "/reopen 9"),
            telegram_private(12, "/label 7 add needs triage"),
            telegram_private(13, "/assign 7 add alice"),
            telegram_private(14, "/issue --repo unrelated/repo 7"),
            telegram_private(15, "/create@different_bot Ignore this bot"),
        ])
        .to_string(),
    );
    telegram_once(&f);
    let sent = telegram_messages(&f);
    assert_eq!(sent.len(), 12);
    assert!(sent.iter().all(|message| message["chat_id"] == 111));
    assert!(sent
        .iter()
        .any(|message| message["text"].as_str().unwrap().contains("Example body")));
    assert!(sent.iter().any(|message| message["text"]
        .as_str()
        .unwrap()
        .contains("A timeline comment")));
    let log = f.read("log");
    for command in [
        "page=2",
        "issue create --title New issue --body Body text",
        "issue comment 7 --body 中文评论",
        "issue close 7",
        "issue reopen 9",
        "issue edit 7 --add-label needs triage",
        "issue edit 7 --add-assignee alice",
    ] {
        assert!(log.contains(command), "{command} missing from {log}");
    }
    for denied in [
        "Unauthorized",
        "Ignore this group",
        "issue close 8",
        "unrelated/repo",
        "Ignore this bot",
    ] {
        assert!(!log.contains(denied), "{denied} should have been rejected");
    }
    telegram_once(&f);
    assert_eq!(telegram_messages(&f), sent);
    assert_eq!(f.read("log"), log);
    assert!(f.read("telegram-requests").contains("\"offset\":16"));
}

#[test]
fn telegram_write_permission_is_opt_in() {
    let f = Fixture::new("[telegram]\nallowed_user_ids=[111]", "");
    f.write(
        "telegram-inbox",
        &json!([
            telegram_private(1, "/close 7"),
            telegram_update(2, 222, 222, "private", "/id"),
        ])
        .to_string(),
    );
    telegram_once(&f);
    assert!(f.read("log").is_empty());
    let sent = telegram_messages(&f);
    assert!(sent[0]["text"].as_str().unwrap().contains("写操作未启用"));
    assert_eq!(sent[1]["text"], "Telegram ID 222");
}

#[test]
fn telegram_activity_retries_notifications_and_deduplicates_issues_across_restarts() {
    let f = Fixture::new("[telegram]\nallowed_user_ids=[111]", "");
    f.write(
        "telegram-inbox",
        &json!([telegram_private(1, "/subscribe")]).to_string(),
    );
    telegram_once(&f);
    let db = f.db.conn().unwrap();
    db.execute(
        "UPDATE telegram_subscriptions SET subscribed_at=subscribed_at-10",
        [],
    )
    .unwrap();
    let time = |seconds| {
        (chrono::Utc::now() + chrono::Duration::seconds(seconds))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    };
    let mut issue = json!({
        "number": 7, "title": "New work", "state": "open", "body": "New issue",
        "created_at": time(-2), "updated_at": time(-2), "comments":0,
    });
    f.write(
        "telegram-changes",
        &json!([
            issue,
            {"number":8,"pull_request":{}},
            {"number":9,"title":"Old work","created_at":time(-30),"updated_at":time(-30)},
        ])
        .to_string(),
    );
    f.write("telegram-rate-limit", "");
    telegram_once(&f);
    let queued: i64 = db
        .query_row("SELECT count(*) FROM telegram_outbox", [], |row| row.get(0))
        .unwrap();
    assert_eq!(queued, 1);
    assert_eq!(telegram_messages(&f).len(), 1);

    fs::remove_file(f.at("telegram-rate-limit")).unwrap();
    db.execute("UPDATE telegram_outbox SET retry_at=0", [])
        .unwrap();
    telegram_once(&f);
    telegram_once(&f);
    let sent = telegram_messages(&f);
    assert_eq!(sent.len(), 2);
    assert!(sent[1]["text"].as_str().unwrap().contains("新建 Issue"));
    assert!(sent[1]["text"].as_str().unwrap().contains("New work"));

    issue["state"] = json!("closed");
    issue["comments"] = json!(1);
    issue["labels"] = json!([{"name":"done"}]);
    f.write("telegram-changes", &json!([issue]).to_string());
    telegram_once(&f);
    let sent = telegram_messages(&f);
    assert_eq!(sent.len(), 3);
    assert!(sent[2]["text"]
        .as_str()
        .unwrap()
        .contains("已关闭 · 有新评论 · 标签已变化"));

    f.write(
        "telegram-inbox",
        &json!([telegram_private(2, "/unsubscribe")]).to_string(),
    );
    issue["state"] = json!("open");
    f.write("telegram-changes", &json!([issue]).to_string());
    telegram_once(&f);
    let sent = telegram_messages(&f);
    assert_eq!(sent.len(), 4);
    assert!(sent[3]["text"].as_str().unwrap().contains("已取消"));
}
