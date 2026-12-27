use ctoloop_rust::{
    agent::{usage, valid, CONTRACTS},
    config::{relative, Blueprint, Check, Config, Repo},
    delivery::{check_paths, criteria, plan, score, verify, Item},
    github::{label, number, reduce, stage},
    images::{allowed, extension, urls},
    process::{clip, freeze, git, origin, run, tail},
    production::copy_tracked,
    service::branch,
};
use serde_json::{json, Value as V};
use std::{fs, path::Path, process::Command};
use url::Url;

fn parse(s: &str) -> anyhow::Result<Config> {
    Config::parse(s, Path::new("/tmp"))
}
const REPO: &str = "\n[[repositories]]\nrepository='org/repo'\npath='repo'\n";
const CHECK: &str = "\n[[repositories.validation]]\nname='tests'\nargv=['true']\n";
#[test]
fn example() {
    let cfg = parse(include_str!("../config.example.toml")).unwrap();
    assert!(cfg.workflow.durable() && cfg.workflow.governed());
    let looper = &cfg.workflow.looper;
    assert!(looper.enabled && looper.require_new_evidence && looper.prevent_repeated_strategy);
    assert_eq!(looper.replan_after_stalls, 2);
    assert_eq!(looper.pause_after_stalls, 3);
    assert_eq!(cfg.workflow.max_iterations, 3);
    let knowledge = &cfg.workflow.knowledge;
    assert!(knowledge.enabled && knowledge.record_failures && knowledge.record_accepted_solutions);
    assert!(!cfg.repositories[0].github.observe_checks);
    assert_eq!(cfg.repositories[0].validation[0].name, "tests");
    assert_eq!(cfg.codex.model, "gpt-6.3-astra")
}
#[test]
fn legacy() {
    let c=parse("[github]\nrepository='org/repo'\npoll_seconds=30\n[repository]\npath='foo'\n[[validation.commands]]\nname='test'\nargv=['echo']\n[[production.commands]]\nname='deploy'\nargv=['true']").unwrap();
    let r = c.repo(None).unwrap();
    assert_eq!(r.repository, "org/repo");
    assert_eq!(r.validation.len(), 1);
    assert_eq!(r.production_commands.len(), 1);
    assert_eq!(c.scheduler.poll_seconds, 30)
}
#[test]
fn per_repo_settings() {
    let cfg=parse(&format!("[github]\nready_label='approved'\nauth_user='alice'\n{REPO}\n[repositories.github]\nauth_user='bob'\nauth_config_dir='gh'\n[[repositories]]\nrepository='other/repo'\npath='alt'\nworktree_root='alt-work'")).unwrap();
    assert!(cfg.repo(None).is_err());
    assert!(cfg.repo(Some("missing/repo")).is_err());
    let first = cfg.repo(Some("org/repo")).unwrap();
    assert_eq!(first.github.ready_label, "approved");
    assert_eq!(first.github.auth_user, "bob");
    assert!(first.github.auth_config_dir.ends_with("/gh"));
    assert_eq!(cfg.repositories[1].github.auth_user, "alice")
}
#[test]
fn workflow_default_rounds() {
    let c=parse(&format!("[workflow]\nenabled=true\n[workflow.looper]\nenabled=true\n[workflow.compete]\nenabled=true\ntrigger_after_failures=4{REPO}{CHECK}")).unwrap();
    assert!(c.workflow.durable() && c.workflow.governed());
    assert_eq!(c.workflow.max_iterations, 5)
}
macro_rules! invalid_settings{($($name:ident:$s:literal;)+)=>{$(#[test]fn $name(){assert!(parse(&format!("{}{REPO}{CHECK}",$s)).is_err())})+}}
invalid_settings! {
zero_rounds:"[workflow]\nmax_iterations=0";
too_many_rounds:"[workflow]\nmax_iterations=9";
heartbeat_too_fast:"[workflow.runtime]\nheartbeat_seconds=9";
lease_too_short:"[workflow.runtime]\nlease_seconds=300";
stall_before_expiry:"[workflow.runtime]\nstalled_after_seconds=800";
too_many_recoveries:"[workflow.runtime]\nmax_recovery_attempts=11";
too_many_attempts:"[workflow.runtime]\nmax_execution_attempts=21";
no_execution:"[workflow.runtime]\nmax_execution_attempts=0";
zero_retry_delay:"[workflow.runtime]\nretry_backoff_seconds=0";
poll_too_fast:"[workflow.runtime]\npoll_fallback_seconds=9";
zero_deadline:"[workflow.runtime]\nmax_wait_hours=0";
missing_blueprint:"[workflow.blueprint]\nverify_lean=true";
zero_items:"[workflow.blueprint]\nmax_items=0";
too_deep:"[workflow.blueprint]\nmax_depth=33";
zero_workers:"[workflow.strategy]\nmax_workers=0";
too_many_candidates:"[workflow.compete]\nmax_candidates=9";
too_late:"[workflow.compete]\ntrigger_after_failures=8";
no_replan:"[workflow.looper]\nreplan_after_stalls=0";
pause_before_replan:"[workflow.looper]\npause_after_stalls=2";
negative_budget:"[workflow.budget]\nmax_tokens_per_issue=-1";
too_many_calls:"[workflow.budget]\nmax_agent_calls_per_issue=10001";
too_many_minutes:"[workflow.budget]\nmax_runtime_minutes=10081";
missing_runtime:"[workflow]\nenabled=true\n[workflow.runtime]\nenabled=false\n[workflow.production]\ndurable_update=true";
health_without_update:"[workflow.production]\nverify_after_update=true";
unverified:"[workflow]\nenabled=true\nindependent_verifier=false\n[workflow.oracle]\nenabled=true";
unfrozen:"[workflow]\nenabled=true\n[workflow.oracle]\nenabled=true\nfreeze_before_execution=false";
no_receipts:"[workflow]\nenabled=true\n[workflow.oracle]\nenabled=true\nrequire_receipt=false";
skip_rerun:"[workflow]\nenabled=true\n[workflow.oracle]\nenabled=true\nrerun_before_acceptance=false";
unscoped:"[workflow]\nenabled=true\n[workflow.blueprint]\nenabled=true\nenforce_owned_paths=false";
unblinded:"[workflow]\nenabled=true\n[workflow.compete]\nenabled=true\nblind_review=false";
stale_evidence:"[workflow]\nenabled=true\n[workflow.looper]\nenabled=true\nrequire_new_evidence=false";
invalid_merge:"[automation]\nmerge_method='overwrite'";
unknown_stage:"[gstack]\nimplementation_skills=['other']";
duplicate_stage:"[gstack]\nreview_skills=['review','review']";
invalid_sandbox:"[codex]\nsandbox='unknown'";
invalid_approval:"[codex]\napproval_policy='ask'";
}
#[test]
fn repository_rules() {
    for text in [
        "",
        "repositories=[]",
        "[repository]\npath='foo'",
        "[[repositories]]\nrepository='user/repo'",
        "[[repositories]]\nrepository='no_owner'\npath='repo'",
    ] {
        assert!(parse(text).is_err(), "{text}")
    }
    for extra in [
        "score_command='missing'",
        "frozen_paths=['../tmp']",
        "production_checkout_path='src'",
        "production_checkout_path='prod/checkout'\nproduction_path='prod'",
        "[[repositories.validation]]\nname='x'\nargv=[]",
        "[[repositories.validation]]\nname='x'\nargv='test'",
        "[[repositories]]\nrepository='org/repo'\npath='b'\nworktree_root='b'",
        "[[repositories]]\nrepository='org/r'\npath='repo'\nworktree_root='b'",
        "[[repositories]]\nrepository='org/r'\npath='b'",
    ] {
        assert!(parse(&format!("{REPO}{extra}")).is_err(), "{extra}")
    }
}
#[test]
fn mandatory_commands() {
    for checks in [
        String::new(),
        format!("{CHECK}{CHECK}"),
        format!("score_command='bad'{CHECK}"),
    ] {
        assert!(parse(&format!(
            "[workflow]\nenabled=true\n[workflow.oracle]\nenabled=true{REPO}{checks}"
        ))
        .is_err())
    }
    assert!(parse(&format!("[workflow]\nenabled=true\n[workflow.production]\ndurable_update=true\nverify_after_update=true{REPO}production_path='prod'")).is_err());
}
fn task(id: &str, deps: &[&str]) -> Item {
    Item {
        id: id.into(),
        goal: format!("write {id}"),
        owned_paths: vec![id.into()],
        depends_on: deps.iter().map(|x| x.to_string()).collect(),
        oracle: "tests".into(),
    }
}
fn dag(items: Vec<Item>) -> anyhow::Result<Vec<Item>> {
    plan(
        items,
        &Blueprint::default(),
        &[Check {
            name: "tests".into(),
            ..Default::default()
        }],
    )
}
#[test]
fn dag_order() {
    let v = dag(vec![task("b", &["a"]), task("a", &[])]).unwrap();
    assert_eq!(v[0].id, "a");
}
#[test]
fn empty_dag() {
    assert!(dag(vec![]).is_err())
}
#[test]
fn missing_dep() {
    assert!(dag(vec![task("a", &["b"])]).is_err())
}
#[test]
fn cycle() {
    assert!(dag(vec![task("a", &["b"]), task("b", &["a"])]).is_err())
}
#[test]
fn duplicate_id() {
    assert!(dag(vec![task("a", &[]), task("a", &[])]).is_err())
}
#[test]
fn max_depth() {
    assert!(dag(vec![
        task("a", &[]),
        task("b", &["a"]),
        task("c", &["b"]),
        task("d", &["c"])
    ])
    .is_err())
}
#[test]
fn max_items() {
    assert!(dag((0..21).map(|n| task(&n.to_string(), &[])).collect()).is_err())
}
#[test]
fn ownership_overlap() {
    let mut b = task("b", &[]);
    b.owned_paths = vec!["a/file".into()];
    assert!(dag(vec![task("a", &[]), b.clone()]).is_err());
    b.depends_on.push("a".into());
    assert!(dag(vec![b, task("a", &[])]).is_ok())
}
#[test]
fn oracle_is_named() {
    let mut t = task("a", &[]);
    t.oracle = "some command".into();
    assert!(dag(vec![t]).is_err())
}
#[test]
fn goal_required() {
    let mut t = task("a", &[]);
    t.goal.clear();
    assert!(dag(vec![t]).is_err())
}
#[test]
fn path_ownership() {
    let paths = vec!["src/main.rs".into()];
    assert!(check_paths(&paths, &["src".into()], &[], &[]).is_ok());
    assert!(check_paths(&paths, &["sr".into()], &[], &[]).is_err());
    assert!(check_paths(&paths, &[".".into()], &["*.rs".into()], &[]).is_err());
    assert!(check_paths(&paths, &[".".into()], &[], &["src".into()]).is_err())
}
macro_rules! bad_paths{($($id:ident:$p:literal;)+)=>{$(#[test]fn $id(){let mut t=task("task",&[]);t.owned_paths=vec![$p.into()];assert!(dag(vec![t]).is_err());})+}}
bad_paths! {
absolute:"/tmp/src";
parent:"src/../cfg";
git_dir:".Git/hooks";
empty:"";
root:".";
wildcard:"src/*";
blank_component:"foo//bar";
backslash:"src\\test";
nul:"file\0name";
line_break:"hello\nthere";
question_mark:"src/?";
class_pattern:"[ab]";
}
#[test]
fn safe_relative() {
    assert!(relative("src/mod.rs"));
    assert!(relative(".gitignore"));
    assert!(!relative("../outside"))
}
#[test]
fn metric() {
    for bad in [
        "SCORE: NaN",
        "SCORE: inf",
        "SCORE: -inf",
        "",
        "SCORE: 1\nSCORE: 2",
        "score: 9",
        "SCORE: 1.5ms",
    ] {
        assert!(score(bad).is_err(), "{bad}")
    }
    assert_eq!(score("log\nSCORE: -1.2\n").unwrap(), -1.2)
}
#[test]
fn verifier_evidence() {
    let mut v = json!({"verdict":"pass","summary":"ok","criteria":[{"criterion":"ok","evidence":"receipt","status":"satisfied"}],"findings":[]});
    let c = vec!["ok".into()];
    assert!(verify(&v, &c).is_ok());
    assert!(verify(&v, &["other".into()]).is_err());
    v["criteria"][0]["status"] = json!("inconclusive");
    assert!(verify(&v, &c).is_err());
    v["criteria"][0]["status"] = json!("satisfied");
    v["findings"] = json!(["problem"]);
    assert!(verify(&v, &c).is_err());
}
#[test]
fn schema_validation() {
    let mut v = json!({"intent":"code_change","reason":"ok","answer":"","playbook":"feature","exit_criteria":[]});
    assert!(valid(&v, &CONTRACTS["triage"]));
    v["extra"] = json!(true);
    assert!(!valid(&v, &CONTRACTS["triage"]));
    v.as_object_mut().unwrap().remove("extra");
    v["playbook"] = json!("bogus");
    assert!(!valid(&v, &CONTRACTS["triage"]));
    assert!(criteria(&v).is_err());
}
#[test]
fn default_criteria() {
    for k in [
        "maintenance",
        "bug_fix",
        "performance",
        "feature",
        "documentation",
        "refactor",
    ] {
        assert_eq!(criteria(&json!({"playbook":k})).unwrap().len(), 3)
    }
}
#[test]
fn model_usage() {
    let line = json!({"type":"turn.completed","usage":{"input_tokens":2,"output_tokens":3}});
    assert_eq!(usage(&format!("invalid\n{line}\n{line}")), Some(10));
    assert!(usage("{}").is_none());
    assert!(usage(r#"{"type":"turn.completed"}"#).is_none())
}
#[test]
fn approved_hosts() {
    for u in [
        "https://github.com/user-attachments/assets/foo",
        "https://objects.githubusercontent.com/a",
        "https://user-images.githubusercontent.com/foo",
        "https://private-user-images.githubusercontent.com/img",
    ] {
        assert!(allowed(&Url::parse(u).unwrap(), false))
    }
}
#[test]
fn disallowed_hosts() {
    for u in [
        "http://github.com/user-attachments/assets/x",
        "https://github.com/other",
        "https://github.com:8443/user-attachments/assets/x",
        "https://test@github.com/user-attachments/assets/foo",
        "https://example.org/image.png",
    ] {
        assert!(!allowed(&Url::parse(u).unwrap(), true))
    }
}
#[test]
fn redirected_asset() {
    let u = Url::parse("https://github-production-user-asset-abcd.s3.amazonaws.com/x").unwrap();
    assert!(allowed(&u, true));
    assert!(!allowed(&u, false))
}
#[test]
fn issue_images() {
    let v = json!({"body":"![logo](https://github.com/user-attachments/assets/a)","comments":[{"body":"<img src='https://objects.githubusercontent.com/b'> ![](https://github.com/user-attachments/assets/a)"}]});
    assert_eq!(urls(&v).unwrap().len(), 2)
}
#[test]
fn magic_bytes() {
    for (bytes, ext) in [
        (b"\xff\xd8\xff".as_slice(), "jpg"),
        (b"GIF89a", "gif"),
        (b"GIF87a", "gif"),
        (b"RIFF1234WEBP", "webp"),
        (b"\x89PNG\r\n\x1a\n", "png"),
    ] {
        assert_eq!(extension(bytes), Some(ext))
    }
    assert_eq!(extension(b"text"), None)
}
#[test]
fn lifecycle() {
    let v = reduce(
        &json!({"state":"OPEN","headRefOid":"sha","statusCheckRollup":[{"status":"COMPLETED","conclusion":"SUCCESS"},{"state":"SUCCESS"}],"reviews":[{"author":{"login":"a"},"state":"CHANGES_REQUESTED","submittedAt":"1"},{"author":{"login":"a"},"state":"APPROVED","submittedAt":"2"}]}),
    );
    assert_eq!(v["checks"], "success");
    assert_eq!(v["review"], "approved");
    assert_eq!(stage(&v, "sha"), "merge_ready");
    assert_eq!(stage(&v, "prior"), "head_changed")
}
#[test]
fn priority() {
    let v = reduce(&json!({"statusCheckRollup":[{"state":"PENDING"},{"conclusion":"TIMED_OUT"}]}));
    assert_eq!(stage(&v, ""), "ci_failed");
    assert_eq!(stage(&reduce(&json!({})), ""), "awaiting_ci")
}
#[test]
fn review_changes() {
    assert_eq!(
        stage(
            &json!({"checks":"success","review":"changes_requested"}),
            ""
        ),
        "review_changes_requested"
    )
}
#[test]
fn blocked() {
    for status in ["DIRTY", "BEHIND", "BLOCKED"] {
        assert_eq!(
            stage(&json!({"checks":"success","merge_state":status}), ""),
            "merge_blocked"
        )
    }
}
#[test]
fn draft() {
    assert_eq!(
        stage(&json!({"checks":"success","draft":true}), ""),
        "awaiting_ready_for_review"
    )
}
#[test]
fn pr_link() {
    assert_eq!(
        number("https://github.com/org/a/pull/8?x=a", "org/a").unwrap(),
        8
    );
    assert!(number("https://github.com/org/b/pull/8", "org/a").is_err());
    assert!(number("https://github.com/org/a/pull/0", "org/a").is_err())
}
#[test]
fn labels() {
    assert!(label(&json!({"labels":[{"name":"ready"}]}), "ready"));
    assert!(!label(&V::Null, "ready"))
}
#[test]
fn branch_name() {
    assert_eq!(
        branch(&Repo::default(), 10, "A small fix"),
        "codex/issue-10-a-small-fix"
    );
    assert_eq!(branch(&Repo::default(), 11, "修复"), "codex/issue-11-fix")
}
#[test]
fn utf8_boundaries() {
    assert_eq!(clip("中文例子", 2), "中文");
    assert_eq!(tail("中文例子", 2), "例子")
}
#[test]
fn process_timeout() {
    let mut cmd = Command::new("sleep");
    let o = run(cmd.arg("2"), "", 0).unwrap();
    assert_eq!(o.code, 124)
}
#[test]
fn no_shell() {
    let c = ctoloop_rust::process::command(
        &Check {
            argv: vec!["echo".into(), "$HOME".into()],
            ..Default::default()
        },
        Path::new("."),
        &Repo::default(),
        5,
    )
    .unwrap();
    assert_eq!(c.text.trim(), "$HOME")
}
#[test]
fn glob_is_frozen() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let check = Check {
        name: "ts".into(),
        argv: vec!["echo".into(), "*.rs".into()],
        expand_globs: true,
        ..Default::default()
    };
    assert!(freeze(p, std::slice::from_ref(&check)).is_err());
    fs::write(p.join("hello.rs"), "").unwrap();
    let frozen = freeze(p, &[check]).unwrap();
    fs::write(p.join("other.rs"), "").unwrap();
    assert_eq!(frozen[0].argv, vec!["echo", "hello.rs"])
}
#[test]
fn remote_forms() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    git(p, &["init"]).unwrap();
    let r = Repo {
        repository: "org/repo".into(),
        ..Default::default()
    };
    git(
        p,
        &["remote", "add", "origin", "https://github.com/other/repo"],
    )
    .unwrap();
    assert!(origin(p, &r).is_err());
    for u in [
        "https://github.com/org/repo.git",
        "git@github.com:org/repo",
        "ssh://git@github.com/org/repo",
    ] {
        git(p, &["remote", "set-url", "origin", u]).unwrap();
        origin(p, &r).unwrap()
    }
}
#[test]
fn copy_and_delete_tracked_only() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let dest = tempfile::tempdir().unwrap();
    git(p, &["init"]).unwrap();
    fs::write(p.join("old"), "old").unwrap();
    git(p, &["add", "."]).unwrap();
    let first = git(p, &["write-tree"]).unwrap();
    fs::remove_file(p.join("old")).unwrap();
    fs::write(p.join("new"), "new").unwrap();
    git(p, &["add", "--all"]).unwrap();
    let second = git(p, &["write-tree"]).unwrap();
    fs::write(dest.path().join("old"), "old").unwrap();
    fs::write(dest.path().join("runtime"), "keep").unwrap();
    copy_tracked(p, dest.path(), &first, &second).unwrap();
    assert!(!dest.path().join("old").exists());
    assert!(dest.path().join("runtime").exists());
    assert!(dest.path().join("new").exists())
}
