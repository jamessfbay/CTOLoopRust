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
        for name in ["git", "gh", "codex", "check"] {
            let dest = f.at("bin").join(name);
            fs::copy(Path::new("tests/fixtures").join(name), &dest).unwrap();
            fs::set_permissions(dest, fs::Permissions::from_mode(0o755)).unwrap();
        }
        f.write("issue",r#"{"number":7,"state":"OPEN","author":{"login":"alice"},"title":"Example","body":"make a change","labels":[{"name":"agent:ready"}],"comments":[],"url":"issue-url"}"#);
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
    assert!(f.run(&["history"]).contains("pr-open"));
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
fn recovery_creates_missing_pr() {
    let f = Fixture::new("", "");
    f.write("create-fail", "");
    f.go();
    f.expect(JOB, "pending");
    assert_eq!(f.status(JOB)["payload"]["delivery_phase"], "pushed");
    fs::remove_file(f.at("create-fail")).unwrap();
    f.wake();
    f.tick();
    f.expect(JOB, "completed");
    assert_eq!(f.read("model").matches("implementation ").count(), 1);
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
    let result = f.command().arg("security-audit").output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("unavailable"));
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

#[test]
fn restart_after_sigkill_during_pr_creation() {
    let f = Fixture::new("", "");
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
    f.tick();
    f.expect(JOB, "completed");
    assert_eq!(f.status(JOB)["recovery_attempts"], 1);
    assert_eq!(f.read("model").matches("implementation ").count(), 1);
    assert!(f.at("pr").exists());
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
    assert!(f.read("log").contains("issue list"));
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
