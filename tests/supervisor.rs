use anyhow::Result;
use ctoloop_rust::process::run;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::{env, fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};
use tempfile::TempDir;

const CONFIG: &str = r#"
[supervisor]
enabled = true
[telegram]
allowed_user_ids = [111]
allow_issue_writes = true
[[repositories]]
repository = "org/repo"
path = "repo"
worktree_root = "work"
[[repositories.validation]]
name = "tests"
argv = ["check", "tests"]
"#;

struct Fixture(TempDir);

impl Fixture {
    fn at(&self, file: &str) -> PathBuf {
        self.0.path().join(file)
    }

    fn command(&self, exe: &str) -> Result<Command> {
        let mut cmd = Command::new(exe);
        let path = env::var_os("PATH").unwrap();
        let paths = std::iter::once(self.at("bin")).chain(env::split_paths(&path));
        cmd.current_dir(self.0.path())
            .env_clear()
            .env("PATH", env::join_paths(paths)?)
            .env("HOME", self.0.path())
            .env("FIX", self.0.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "file");
        Ok(cmd)
    }

    fn new() -> Result<Self> {
        let f = Self(tempfile::tempdir()?);
        fs::create_dir(f.at("repo"))?;
        fs::write(f.at("repo/result"), "baseline\n")?;
        for args in [
            &["init"][..],
            &["symbolic-ref", "HEAD", "refs/heads/main"],
            &["add", "result"],
            &[
                "-c",
                "user.name=Tests",
                "-c",
                "user.email=tests@example.com",
                "commit",
                "-m",
                "baseline",
            ],
        ] {
            run(
                f.command("git")?.current_dir(f.at("repo")).args(args),
                "",
                10,
            )?
            .checked()?;
        }

        fs::create_dir(f.at("bin"))?;
        for (name, script) in [
            ("curl", include_str!("fixtures/curl")),
            ("gh", GH),
            ("codex", CODEX),
            ("check", CHECK),
        ] {
            let path = f.at("bin").join(name);
            fs::write(&path, script)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        }
        fs::write(f.at("config.toml"), CONFIG)?;
        fs::write(f.at("calls"), "")?;
        Ok(f)
    }

    fn once(&self, action: &str) -> Result<()> {
        let mut cmd = self.command(env!("CARGO_BIN_EXE_ctoloop"))?;
        cmd.args(["--config", "config.toml", action, "--once"]);
        if action == "telegram" {
            cmd.env("CTOLOOP_TELEGRAM_BOT_TOKEN", "901:fixture_secret");
        } else {
            cmd.env("CTOLOOP_CONTROL_GITHUB_TOKEN", "fixture-control");
        }
        let out = run(&mut cmd, "", 30)?;
        assert_eq!(out.code, 0, "{action}: {}\n{}", out.text, out.err);
        Ok(())
    }

    fn ingest(&self) -> Result<Connection> {
        let update = json!([{"update_id": 1, "message": {
            "message_id": 42, "from": {"id": 111}, "chat": {"id": 111, "type": "private"},
            "text": "创建任务 修复代码，迭代两轮"
        }}]);
        fs::write(self.at("telegram-inbox"), update.to_string())?;
        self.once("telegram")?;
        fs::write(self.at("telegram-inbox"), "[]")?;
        assert_eq!(fs::read_to_string(self.at("calls"))?, "");
        let db = Connection::open_with_flags(
            self.at("state/runs.sqlite3"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let goal: String = db.query_row(
            "SELECT goal FROM missions WHERE bot=901 AND owner=111
             AND target=2 AND round=0 AND state='queued' AND issue IS NULL",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(goal, "修复代码");
        assert!(self.messages()?.iter().any(|text| text.contains("已排队")));
        Ok(db)
    }

    fn round(&self, db: &Connection, completed: i64, expected: &str) -> Result<()> {
        let before = self.messages()?;
        self.once("supervise")?;
        let (round, state, report): (i64, String, String) = db.query_row(
            "SELECT round,state,last FROM missions WHERE issue=52",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        assert_eq!((round, state.as_str()), (completed, expected), "{report}");
        let master: String = db.query_row(
            "SELECT thread FROM mission_sessions WHERE role='master'",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(master, "01930000-0000-7000-8000-000000000001");

        // The supervisor queues notifications; only the next Telegram poll sends them.
        assert_eq!(self.messages()?, before);
        self.once("telegram")?;
        let sent = self.messages()?;
        let notices = &sent[before.len()..];
        assert!(
            notices.iter().any(|text| text.contains("#52")
                && text.contains(expected)
                && text.contains(&report)),
            "{notices:?}"
        );
        Ok(())
    }

    fn messages(&self) -> Result<Vec<String>> {
        fs::read_to_string(self.at("telegram-sent"))?
            .lines()
            .map(|line| {
                let message: Value = serde_json::from_str(line)?;
                assert_eq!(message["chat_id"], 111);
                Ok(message["text"].as_str().unwrap().to_owned())
            })
            .collect()
    }
}

const FIRST: &str =
    "master start\nproject start\nworker ephemeral\nvalidation\nreview ephemeral\nhandoff resume\n";

#[test]
fn example_config_requires_an_operator_and_accepts_local_settings() -> Result<()> {
    use ctoloop_rust::config::Config;
    let root = tempfile::tempdir()?;
    let sample = include_str!("../examples/supervisor.toml");
    assert!(Config::parse(sample, root.path()).is_err());
    let configured = sample.replace("allowed_user_ids = []", "allowed_user_ids = [111]");
    let cfg = Config::parse(&configured, root.path())?;
    assert!(cfg.supervisor.enabled && cfg.workflow.governed());
    assert!(Config::parse(
        &configured.replace("per_project = 6", "per_project = 7"),
        root.path()
    )
    .is_err());
    Ok(())
}

#[test]
fn telegram_task_runs_one_round_per_invocation_and_reuses_master() -> Result<()> {
    let f = Fixture::new()?;
    let db = f.ingest()?;
    f.round(&db, 1, "queued")?;
    assert_eq!(fs::read_to_string(f.at("calls"))?, FIRST);
    f.round(&db, 2, "done")?;
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        format!("{FIRST}{}", FIRST.replace("start", "resume"))
    );
    assert_eq!(fs::read_to_string(f.at("repo/result"))?, "baseline\n");
    assert_eq!(
        fs::read_to_string(f.at("work/issue-52/result"))?,
        "baseline\nfixed\nfixed\n"
    );

    let comments = fs::read_to_string(f.at("comments"))?;
    assert_eq!(comments.lines().count(), 2);
    for (index, line) in comments.lines().enumerate() {
        let comment: Value = serde_json::from_str(line)?;
        let body = comment["body"].as_str().unwrap();
        assert!(body.contains(&format!("handoff-{}", index + 1)), "{body}");
        assert!(
            body.contains("passed=tests") && body.contains("review=true: pass"),
            "{body}"
        );
        assert!(
            body.contains("Summary: ok") && body.contains("Next: continue"),
            "{body}"
        );
    }
    let sent = f.messages()?;
    f.once("telegram")?;
    assert_eq!(f.messages()?, sent);
    Ok(())
}

#[test]
fn failed_master_resume_blocks_without_replacing_the_thread() -> Result<()> {
    let f = Fixture::new()?;
    let db = f.ingest()?;
    f.round(&db, 1, "queued")?;
    fs::write(f.at("fail-resume"), "")?;
    f.round(&db, 1, "blocked")?;
    f.once("supervise")?;
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        format!("{FIRST}master resume\nresume failed\n")
    );
    Ok(())
}

#[test]
fn failed_validation_blocks_despite_positive_handoff() -> Result<()> {
    let f = Fixture::new()?;
    let db = f.ingest()?;
    fs::write(f.at("fail-check"), "")?;
    f.round(&db, 0, "blocked")?;
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        "master start\nproject start\nworker ephemeral\nvalidation\nhandoff resume\n"
    );
    Ok(())
}

#[test]
fn lost_github_reply_retries_publication_not_work() -> Result<()> {
    let f = Fixture::new()?;
    let db = f.ingest()?;
    fs::write(f.at("lose-receipt"), "")?;
    let mut worker = f.command(env!("CARGO_BIN_EXE_ctoloop"))?;
    worker
        .args(["supervise", "--once"])
        .env("CTOLOOP_CONTROL_GITHUB_TOKEN", "fixture-control");
    assert_ne!(run(&mut worker, "", 30)?.code, 0);
    assert_eq!(fs::read_to_string(f.at("calls"))?, FIRST);
    assert_eq!(fs::read_to_string(f.at("comments"))?.lines().count(), 1);
    let update = json!([{"update_id":2,"message":{"message_id":43,"from":{"id":111},
        "chat":{"type":"private","id":111},"text":"继续"}}]);
    fs::write(f.at("telegram-inbox"), update.to_string())?;
    f.once("telegram")?;
    f.round(&db, 1, "queued")?;
    assert_eq!(fs::read_to_string(f.at("calls"))?, FIRST);
    assert_eq!(fs::read_to_string(f.at("comments"))?.lines().count(), 1);
    Ok(())
}

#[test]
fn reply_selection_deduplication_and_restart_are_owner_scoped() -> Result<()> {
    use ctoloop_rust::{service::Service, supervisor};
    let f = Fixture::new()?;
    let svc = Service::new(&f.at("config.toml"))?;
    supervisor::init(&svc)?;
    let db = svc.db.conn()?;
    let send = |user: i64, id: i64, text: &str, reply: Option<i64>| {
        let mut msg = json!({"message_id":id,"from":{"id":user},"chat":{"type":"private","id":user},"text":text});
        if let Some(target) = reply {
            msg["reply_to_message"] = json!({"message_id":target});
        }
        supervisor::ingest(&svc, &db, 901, &msg)
    };
    send(112, 1, "创建任务 不允许", None)?;
    send(111, 1, "继续吗？", None)?;
    send(111, 2, "修复缓存错误，迭代三轮", None)?;
    send(111, 2, "修复缓存错误，迭代三轮", None)?;
    send(111, 3, "创建任务 更新说明", None)?;
    db.execute_batch(
        "UPDATE mission_notices SET sent_id=210 WHERE mission=1;
                      UPDATE missions SET issue=100+id;",
    )?;
    let count = |state: &str| {
        db.query_row(
            "SELECT count(*) FROM missions WHERE state=?",
            [state],
            |r| r.get::<_, i64>(0),
        )
    };
    send(111, 4, "暂停", None)?;
    send(111, 5, "#102 暂停", Some(210))?;
    assert_eq!(count("queued")?, 2);
    send(111, 6, "暂停", Some(210))?;
    assert_eq!(count("paused")?, 1);
    send(111, 7, "修复缓存超时", Some(210))?;
    assert_eq!(
        db.query_row("SELECT mission FROM mission_guidance", [], |r| r
            .get::<_, i64>(0))?,
        1
    );
    db.execute("UPDATE missions SET state='running' WHERE id=2", [])?;
    supervisor::run(&svc, true)?;
    assert_eq!(count("paused")?, 2);
    send(111, 8, "停止所有任务", None)?;
    send(111, 9, "#102 继续", None)?;
    assert_eq!(count("stopped")?, 2);
    assert_eq!(fs::read_to_string(f.at("calls"))?, "");
    Ok(())
}

#[test]
fn local_binding_requires_the_exact_issue_and_resumes_on_first_turn() -> Result<()> {
    let f = Fixture::new()?;
    let id = "01930000-0000-7000-8000-000000000001";
    fs::write(
        f.at("config.toml"),
        format!("{CONFIG}\n[supervisor.master_bindings]\n\"52\"=\"{id}\"\n"),
    )?;
    let db = f.ingest()?;
    f.round(&db, 1, "queued")?;
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        FIRST.replacen("master start", "master resume", 1)
    );
    Ok(())
}

const CHECK: &str = r#"#!/usr/bin/env bash
set -eu
[[ $1 == tests && $(tail -n 1 result) == fixed ]]
root=${0%/bin/check}
echo validation >> "$root/calls"
[[ ! -f "$root/fail-check" ]]
"#;

const CODEX: &str = r#"#!/usr/bin/env bash
set -eu
[[ " $* " == *" exec "* && " $* " == *" --json "* ]]
[[ -z ${CTOLOOP_CONTROL_GITHUB_TOKEN+x} && -z ${GH_TOKEN+x} ]]
mode=start
sandbox=
while (( $# )); do
  case "$1" in
    --sandbox) sandbox=$2; shift ;;
    --ephemeral) mode=ephemeral ;;
    resume) mode=resume; resumed=$2; shift ;;
  esac
  shift
done
prompt=$(cat)
master=01930000-0000-7000-8000-000000000001
case "$prompt" in
  *NOX_MASTER_PLAN*)
    role=master
    id=$master
    reply='{"projects":[{"repository":"org/repo","objective":"fix it"}]}' ;;
  *NOX_PROJECT_PLAN*)
    role=project
    id=01930000-0000-7000-8000-000000000002
    reply='{"workers":["fix it"]}' ;;
  *NOX_HANDOFF*)
    role=handoff
    id=$master
    reply='{"summary":"ok","next":"continue","complete":false}' ;;
  *NOX_REVIEW*)
    role=review
    id=01930000-0000-7000-8000-000000000003
    reply='{"passed":true,"summary":"pass"}' ;;
  *)
    [[ $prompt == *"fix it"* && $mode == ephemeral && $sandbox == workspace-write ]]
    role=worker
    id=01930000-0000-7000-8000-000000000004
    echo fixed >> result
    reply='fixed result' ;;
esac
echo "$role $mode" >> "$HOME/calls"
[[ $role == worker || $sandbox == read-only ]]
if [[ $mode == resume ]]; then
  [[ $resumed == "$id" ]]
  if [[ $id == "$master" && -f "$HOME/fail-resume" ]]; then
    echo 'resume failed' >> "$HOME/calls"
    exit 19
  fi
fi
printf '{"type":"thread.started","thread_id":"%s"}\n' "$id"
printf '{"type":"item.completed","item":{"type":"agent_message","text":"%s"}}\n' "${reply//\"/\\\"}"
echo '{"type":"turn.completed","usage":{"input_tokens":9,"output_tokens":1}}'
"#;

// Keep the original JSON bodies (including idempotency markers) across CLI invocations.
const GH: &str = r#"#!/usr/bin/env bash
set -eu
[[ $GH_TOKEN == fixture-control && -z ${CTOLOOP_TELEGRAM_BOT_TOKEN+x} ]]
repo=jamessfbay/PERFIT-DEV
issues="repos/$repo/issues"
issue() {
  local data
  data=$(cat "$FIX/issue")
  printf '{"number":52,"html_url":"https://github.com/%s/issues/52","user":{"id":7},"comments":%s,%s\n' \
    "$repo" "$(wc -l < "$FIX/comments")" "${data:1}"
}
case "$1 $2" in
  "repo view")
    [[ $3 == "$repo" ]]
    printf '{"nameWithOwner":"%s","visibility":"PRIVATE","hasIssuesEnabled":true}\n' "$repo" ;;
  "api user") echo '{"id":7}' ;;
  "api $issues?"*)
    echo '['
    if [[ -f "$FIX/issue" ]]; then issue; fi
    echo ']' ;;
  "api $issues")
    [[ "$*" == *"--method POST"* && ! -e "$FIX/issue" ]]
    cat > "$FIX/issue"
    touch "$FIX/comments"
    issue ;;
  "api $issues/52") issue ;;
  "api $issues/52/comments?"*) printf '[%s]\n' "$(paste -sd, "$FIX/comments")" ;;
  "api $issues/52/comments")
    [[ "$*" == *"--method POST"* ]]
    data=$(cat)
    printf '{"issue_url":"https://api.github.com/%s/52","user":{"id":7},%s\n' \
      "$issues" "${data:1}" | tee -a "$FIX/comments"
    [[ ! -f "$FIX/lose-receipt" ]] ;;
  *) echo "unexpected gh: $*" >&2; exit 3 ;;
esac
"#;
