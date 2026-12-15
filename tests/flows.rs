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
        for name in ["git", "gh", "codex", "check", "cargo-audit"] {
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
fn audit_issue_records_report_without_coding_or_publication() {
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
    assert!(!f.read("log").contains("pr create"));
    assert!(!f.read("log").contains("issue comment"));
    assert!(f.read("model").is_empty());
}

const CSO: &str = "[gstack]\nenabled=true\nimplementation_skills=['cso']";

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
    assert!(!f.read("model").contains("stage "));
}

#[test]
fn cso_blocks_push_if_the_dependency_check_reports_an_advisory() {
    let f = Fixture::new(&format!("{CSO}\n[security_audit]\nadvisory_db='repo'"), "");
    f.write("repo/Cargo.lock", "version = 4");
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
    f.write("repo/Cargo.lock", "version = 4");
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
