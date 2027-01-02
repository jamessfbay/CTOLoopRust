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
            "text": "/issue 修复代码，迭代两轮"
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
    "master start\nproject start\nworker start\nvalidation\nreview start\nhandoff resume\n";

#[test]
fn launcher_loads_only_the_bot_token_without_sourcing_the_runtime_file() -> Result<()> {
    use ctoloop_rust::telegram::TOKEN_ENV;
    let f = Fixture::new()?;
    let launch = |mode: &str, override_value: Option<&str>| {
        let mut cmd = f.command("bash")?;
        cmd.arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scripts/supervisor.sh"
        ))
        .args([mode, "--once"])
        .env("CTOLOOP_SUPERVISOR_HOME", f.0.path())
        .env("CTOLOOP_BIN", env!("CARGO_BIN_EXE_ctoloop"));
        if let Some(value) = override_value {
            cmd.env(TOKEN_ENV, value);
        }
        run(&mut cmd, "", 15)
    };
    launch("init", None)?.checked()?;
    let file = f.at(".env");
    assert_eq!(file.metadata()?.permissions().mode() & 0o777, 0o600);
    assert_ne!(launch("telegram", None)?.code, 0);
    let content = format!("exit 93\nFIX=/nonexistent\n{TOKEN_ENV}=\"901:fixture_secret\"");
    fs::write(&file, &content)?;
    launch("init", None)?.checked()?;
    assert_eq!(fs::read_to_string(&file)?, content);
    launch("telegram", None)?.checked()?;
    fs::write(&file, format!("{TOKEN_ENV}=902:wrong_bot\n"))?;
    launch("telegram", Some("901:fixture_secret"))?.checked()?;
    launch("supervise", None)?.checked()?;
    Ok(())
}

#[test]
fn example_config_requires_an_operator_and_accepts_local_settings() -> Result<()> {
    use ctoloop_rust::config::Config;
    let root = tempfile::tempdir()?;
    let sample = include_str!("../examples/supervisor.toml");
    assert!(Config::parse(sample, root.path()).is_err());
    let configured = sample.replace("allowed_user_ids = []", "allowed_user_ids = [111]");
    let cfg = Config::parse(&configured, root.path())?;
    assert!(cfg.supervisor.enabled && cfg.workflow.governed());
    assert_eq!(cfg.supervisor.max_concurrent_issues, 5);
    for bad in [
        "provider='grok'\nworker_model='invalid'",
        "max_workers=7",
        "max_workers=0",
        "model='--bad'",
        "worker_reasoning_effort='wrong'",
    ] {
        let modified =
            configured.replacen("[[repositories]]", &format!("[[repositories]]\n{bad}"), 1);
        assert!(Config::parse(&modified, root.path()).is_err(), "{bad}");
    }
    for n in [0, 1, 2, 32, 33] {
        let parsed = Config::parse(
            &configured.replace(
                "max_concurrent_issues = 5",
                &format!("max_concurrent_issues = {n}"),
            ),
            root.path(),
        );
        assert_eq!(parsed.is_ok(), (1..=32).contains(&n));
    }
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
        format!("{FIRST}{}", FIRST.replacen("start", "resume", 2))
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
fn issue_worker_logs_live_events_without_raw_content_and_keeps_rounds() -> Result<()> {
    let f = Fixture::new()?;
    let db = f.ingest()?;
    let dir = f.at("logs/issues/52");
    let worker = dir.join("repo-worker-1.jsonl");
    fs::write(f.at("worker-progress"), "")?;
    std::thread::scope(|scope| -> Result<()> {
        let run = scope.spawn(|| f.once("supervise"));
        for _ in 0..100 {
            let trace = fs::read_to_string(&worker).unwrap_or_default();
            if trace.contains("运行测试") {
                assert!(!trace.contains("turn.completed"));
                assert!(fs::read_to_string(dir.join("timeline.log"))?.contains("运行测试"));
                fs::write(f.at("finish"), "")?;
                fs::write(f.at("next-step"), "")?;
                return run.join().unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        anyhow::bail!("no live issue progress")
    })?;
    f.round(&db, 2, "done")?;
    assert_eq!(dir.metadata()?.permissions().mode() & 0o777, 0o700);
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o600);
        let text = fs::read_to_string(&path)?;
        for raw in ["DO_NOT_LEAK", "fixed result", "fix it", "fixture-control"] {
            assert!(!text.contains(raw));
        }
    }
    let events = fs::read_to_string(&worker)?
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<Value>>>()?;
    for round in [1, 2] {
        let count = |kind: &str| {
            events
                .iter()
                .filter(|e| e["round"] == round && e["event"] == kind)
                .count()
        };
        assert_eq!(count("turn.completed"), 1);
        assert_eq!(count("step.returned"), 1);
        assert_eq!(count("item.started"), 2);
    }
    assert!(events.iter().any(|e| e["details"]["input_tokens"] == 9));
    assert!(fs::read_to_string(dir.join("summary.md"))?.contains("Verified rounds: 2/2"));
    let timeline = fs::read_to_string(dir.join("timeline.log"))?;
    assert!(timeline.contains("repo Worker 1 · 运行测试 · C1"));
    assert!(timeline.contains("独立复核通过"));
    assert!(timeline.contains("Token 输入 9"));
    assert!(timeline.contains("验收检查 1 · 返回 · exit=0"));
    f.once("supervise")?;
    assert_eq!(fs::read_to_string(dir.join("timeline.log"))?, timeline);
    Ok(())
}

#[test]
fn issue_history_backfills_once_and_unsafe_log_paths_do_not_block_work() -> Result<()> {
    let f = Fixture::new()?;
    let db = f.ingest()?;
    let other = tempfile::tempdir()?;
    std::os::unix::fs::symlink(other.path(), f.at("logs"))?;
    fs::write(f.at("fail-check"), "")?;
    f.round(&db, 0, "blocked")?;
    assert_eq!(fs::read_dir(other.path())?.count(), 0);
    fs::remove_file(f.at("logs"))?;
    f.once("supervise")?;
    let dir = f.at("logs/issues/52");
    let verify = fs::read_to_string(dir.join("repo-verify.jsonl"))?;
    assert!(verify.contains("history.snapshot") && verify.contains("failed"));
    let timeline = fs::read_to_string(dir.join("timeline.log"))?;
    f.once("supervise")?;
    assert_eq!(fs::read_to_string(dir.join("timeline.log"))?, timeline);
    Ok(())
}

#[test]
fn issue_restart_marks_an_interrupted_worker_once() -> Result<()> {
    let f = Fixture::new()?;
    let db = f.ingest()?;
    f.round(&db, 1, "queued")?;
    let writable = Connection::open(f.at("state/runs.sqlite3"))?;
    writable.execute("UPDATE missions SET state='running' WHERE issue=52", [])?;
    writable.execute(
        "UPDATE mission_turns SET state='running',finished=NULL WHERE role='worker:org/repo:1'",
        [],
    )?;
    f.once("supervise")?;
    f.once("supervise")?;
    let worker = fs::read_to_string(f.at("logs/issues/52/repo-worker-1.jsonl"))?;
    assert_eq!(worker.matches("supervisor_restart").count(), 1);
    assert_eq!(fs::read_to_string(f.at("calls"))?, FIRST);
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
    assert!(
        fs::read_to_string(f.at("logs/issues/52/repo-verify.jsonl"))?.contains("validation_failed")
    );
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        "master start\nproject start\nworker start\nvalidation\nhandoff resume\n"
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
        "chat":{"type":"private","id":111},"text":"/issue #52 继续"}}]);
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
    send(112, 1, "/issue 不允许", None)?;
    send(111, 1, "继续吗？", None)?;
    send(111, 2, "/issue 修复缓存错误，迭代三轮", None)?;
    send(111, 2, "/issue 修复缓存错误，迭代三轮", None)?;
    send(111, 3, "/issues 更新说明", None)?;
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
    send(111, 10, "暂停", Some(210))?;
    send(111, 11, "重点修复缓存超时", Some(210))?;
    send(111, 12, "停止所有任务", None)?;
    send(111, 13, "创建 Issue：更新说明", None)?;
    send(111, 14, "/issues", None)?;
    assert!(db.query_row("SELECT EXISTS(SELECT 1 FROM mission_notices WHERE message LIKE '%#101%' AND message LIKE '%#102%')",[], |r|r.get::<_,bool>(0))?);
    assert_eq!(
        db.query_row("SELECT count(*) FROM mission_guidance", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    assert_eq!(count("queued")?, 2);
    send(111, 6, "/issue #101 暂停", Some(210))?;
    assert_eq!(count("paused")?, 1);
    send(111, 7, "/issue #101 重点修复缓存超时", Some(210))?;
    assert_eq!(
        db.query_row("SELECT mission FROM mission_guidance", [], |r| r
            .get::<_, i64>(0))?,
        1
    );
    db.execute("UPDATE missions SET state='running' WHERE id=2", [])?;
    supervisor::run(&svc, true)?;
    assert_eq!(count("paused")?, 2);
    send(111, 8, "/issue 停止所有任务", None)?;
    send(111, 9, "/issue #102 继续", None)?;
    assert_eq!(count("stopped")?, 2);
    assert_eq!(fs::read_to_string(f.at("calls"))?, "");
    Ok(())
}

#[test]
fn chat_and_issue_resume_separate_master_threads() -> Result<()> {
    let f = Fixture::new()?;
    // A mission queued before switching to relay mode retains its own planner.
    let db = f.ingest()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace("enabled = true", "enabled = true\ndirect_master = true"),
    )?;
    for (i, text) in ["当前目录是？", "继续"].iter().enumerate() {
        let update = json!([{"update_id": i+2, "message": {
            "message_id": i+43, "from": {"id":111}, "chat":{"id":111,"type":"private"}, "text": text
        }}]);
        fs::write(f.at("telegram-inbox"), update.to_string())?;
        f.once("telegram")?;
        f.once("supervise")?;
        f.once("telegram")?;
        assert_eq!(
            db.query_row("SELECT round FROM missions WHERE issue=52", [], |r| r
                .get::<_, i64>(0))?,
            i as i64 + 1
        );
        assert_eq!(f.messages()?.last().unwrap(), "direct answer");
    }
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        format!(
            "direct start\n{FIRST}direct resume\n{}",
            FIRST.replacen("start", "resume", 2)
        )
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM mission_sessions JOIN supervisor_chats USING(thread)",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        0
    );
    assert!(!fs::read_to_string(f.at("comments"))?.contains("direct answer"));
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

#[test]
fn conversation_uses_a_private_read_only_thread_without_dispatch() -> Result<()> {
    let f = Fixture::new()?;
    let messages = ["hello", "优化测试，迭代三轮", "派工：修复超时"];
    let inbox=messages.iter().enumerate().map(|(i,t)|json!({"update_id":i+1,
        "message":{"message_id":i+11,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":t}})).collect::<Vec<_>>();
    fs::write(f.at("telegram-inbox"), serde_json::to_string(&inbox)?)?;
    f.once("telegram")?;
    assert!(f.messages()?.iter().any(|s| s.contains("用户验证")));
    f.once("supervise")?;
    f.once("supervise")?;
    f.once("telegram")?;
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        "chat start\nchat resume\n"
    );
    assert_eq!(
        f.messages()?
            .iter()
            .filter(|s| s.contains("snapshot available"))
            .count(),
        2
    );
    assert!(!f.at("issue").exists() && !f.at("work").exists());
    Ok(())
}

#[test]
fn native_pool_keeps_intake_and_chat_alive_while_five_issues_share_checkouts() -> Result<()> {
    let f = Fixture::new()?;
    fs::create_dir_all(f.at("second/.git"))?;
    let config=CONFIG.replace("enabled = true","enabled = true\ndirect_master = true\nnative_codex = true\ndirect_write_all_repositories = true\ngithub_intake = true\ngithub_status = true")
        .replace("[telegram]","[telegram]\nissue_poll_seconds = 10")
        .replace("path = \"repo\"",&format!("path = \"{}\"",f.at("repo").canonicalize()?.display()));
    fs::write(
        f.at("config.toml"),
        format!(
            r#"{config}
[[repositories]]
repository="org/second"
path="{}"
worktree_root="work2"
[[repositories.validation]]
name="tests"
argv=["check","tests"]
"#,
            f.at("second").canonicalize()?.display()
        ),
    )?;
    fs::write(f.at("pool"), "")?;
    fs::write(f.at("bin/gh"), include_str!("fixtures/gh-pool"))?;
    fs::write(f.at("bin/codex"), include_str!("fixtures/codex-app"))?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let mut process = f
        .command(env!("CARGO_BIN_EXE_ctoloop"))?
        .args(["--config", "config.toml", "supervise"])
        .env("CTOLOOP_CONTROL_GITHUB_TOKEN", "fixture-control")
        .spawn()?;
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    let wait = |what: &str, condition: &dyn Fn() -> bool| -> Result<()> {
        for _ in 0..400 {
            if condition() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        anyhow::bail!("timeout: {what}")
    };
    let result = (|| -> Result<()> {
        wait("five sessions", &|| {
            (1..=5).all(|n| f.at(&format!("started-{n}")).exists())
        })?;
        wait("different write roots", &|| {
            f.at("granted-3").exists() && (f.at("granted-1").exists() || f.at("granted-2").exists())
        })?;
        fs::write(f.at("extra"), "")?;
        db.execute(
            "INSERT INTO supervisor_questions(bot,owner,question) VALUES(901,111,'chat')",
            [],
        )?;
        wait("independent Telegram reply", &|| {
            count("SELECT count(*) FROM mission_notices WHERE message='pool answer chat'") == 1
        })?;
        wait("polling at capacity", &|| {
            count("SELECT count(*) FROM missions WHERE state='queued' AND issue=6") == 1
        })?;
        anyhow::ensure!(
            count("SELECT count(*) FROM missions WHERE state='running'") == 5
                && !f.at("started-6").exists()
        );
        let (holder, other) = if f.at("granted-1").exists() {
            (1, 2)
        } else {
            (2, 1)
        };
        anyhow::ensure!(!f.at(&format!("granted-{other}")).exists());
        db.execute(
            "UPDATE missions SET state='stopped', revision=revision+1 WHERE issue=?",
            [holder],
        )?;
        wait("write lease released on stop", &|| {
            f.at(&format!("granted-{other}")).exists()
        })?;
        wait("slot reused", &|| f.at("started-6").exists())?;
        fs::write(f.at("finish-all"), "")?;
        wait("independent handoffs", &|| {
            count("SELECT count(*) FROM missions WHERE state='done'") == 5
        })?;
        anyhow::ensure!(count("SELECT count(*) FROM mission_turns") == 6);
        Ok(())
    })();
    let _ = fs::write(f.at("finish-all"), "");
    unsafe {
        libc::kill(process.id() as i32, libc::SIGTERM);
    }
    process.wait()?;
    result
}

#[test]
#[ignore = "requires CTOLOOP_TEST_CODEX and six real Codex turns; GitHub and Telegram are local fixtures"]
fn live_native_pool() -> Result<()> {
    let f = Fixture::new()?;
    let cfg=CONFIG.replace("enabled = true","enabled = true\ndirect_master = true\nnative_codex = true\ngithub_intake = true\ngithub_status = true")
        .replace("path = \"repo\"",&format!("path = \"{}\"",f.at("repo").canonicalize()?.display()));
    fs::write(f.at("config.toml"),format!("{cfg}\n[codex]\nexecutable = \"{}\"\nmodel = \"gpt-6.3-astra\"\nreasoning_effort = \"high\"\ntimeout_seconds = 120\n",env::var("CTOLOOP_TEST_CODEX")?))?;
    fs::write(f.at("live"), "")?;
    fs::write(f.at("bin/gh"), include_str!("fixtures/gh-pool"))?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let mut child = f
        .command(env!("CARGO_BIN_EXE_ctoloop"))?
        .args(["--config", "config.toml", "supervise"])
        .env("CTOLOOP_CONTROL_GITHUB_TOKEN", "fixture-control")
        .env(
            "CODEX_HOME",
            env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap()).join(".codex")),
        )
        .spawn()?;
    let result = (|| -> Result<()> {
        let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0));
        let mut asked = false;
        let mut overlap = false;
        for _ in 0..800 {
            let active = count("SELECT count(*) FROM mission_turns WHERE state='running'")?;
            if active == 5 && !asked {
                asked = true;
                db.execute("INSERT INTO supervisor_questions(bot,owner,question) VALUES(901,111,'Reply exactly CHAT_OK without tools.')",[])?;
            }
            overlap |= active == 5 && count("SELECT count(*) FROM supervisor_active_turn")? == 1;
            if count("SELECT count(*) FROM missions WHERE state='done'")? == 5
                && count("SELECT count(*) FROM supervisor_chats")? == 1
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        anyhow::ensure!(overlap, "No six-way overlap observed");
        anyhow::ensure!(count("SELECT count(*) FROM (SELECT thread FROM mission_sessions UNION SELECT thread FROM supervisor_chats)")?==6);
        anyhow::ensure!(
            count("SELECT count(*) FROM mission_notices WHERE message='CHAT_OK'")? == 1
        );
        anyhow::ensure!(
            count("SELECT count(*) FROM missions WHERE state='done' AND last LIKE '%baseline%'")?
                == 5
        );
        for i in [1, 2] {
            anyhow::ensure!(
                fs::read_to_string(f.at(&format!("repo/proof-{i}.txt")))?.trim() == "baseline"
            );
        }
        Ok(())
    })();
    unsafe {
        libc::kill(child.id() as i32, libc::SIGTERM);
    }
    child.wait()?;
    result
}

#[test]
fn native_approval_is_single_use_bound_to_operator_message_and_turn() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ndirect_master = true\nnative_codex = true",
        ),
    )?;
    fs::write(f.at("bin/codex"), include_str!("fixtures/codex-app"))?;
    fs::write(
        f.at("telegram-inbox"),
        json!([{"update_id":1,"message":{
        "message_id":1,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":"check"}}])
        .to_string(),
    )?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    std::thread::scope(|scope| -> Result<()> {
        let run = scope.spawn(|| f.once("supervise"));
        for _ in 0..100 {
            if db.query_row("SELECT count(*) FROM supervisor_approvals", [], |r| {
                r.get::<_, i64>(0)
            })? == 1
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        f.once("telegram")?;
        let sent: Value = serde_json::from_str(
            fs::read_to_string(f.at("telegram-sent"))?
                .lines()
                .next()
                .unwrap(),
        )?;
        assert!(sent["text"]
            .as_str()
            .unwrap()
            .contains("curl -I https://example.org"));
        let buttons = &sent["reply_markup"]["inline_keyboard"][0];
        let click = |id: i64, user: i64, mid: i64, index: usize| {
            json!({"update_id":id,"callback_query":{
                "id":id.to_string(),"from":{"id":user,"is_bot":false},"data":buttons[index]["callback_data"],
                "message":{"message_id":mid,"from":{"id":901},"chat":{"type":"private","id":user}}
            }})
        };
        fs::write(
            f.at("telegram-inbox"),
            json!([
                click(2, 112, 1, 1),
                click(3, 111, 9, 1),
                click(4, 111, 1, 0),
                click(5, 111, 1, 1)
            ])
            .to_string(),
        )?;
        f.once("telegram")?;
        run.join().unwrap()
    })?;
    f.once("telegram")?;
    let answers = fs::read_to_string(f.at("telegram-answers"))?;
    assert_eq!(answers.matches("已允许本次请求").count(), 1);
    assert!(!answers.contains("已拒绝"));
    let deleted = fs::read_to_string(f.at("telegram-deleted"))?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<serde_json::Result<Vec<_>>>()?;
    assert_eq!(
        deleted
            .iter()
            .filter(|v| v["message_id"] != 707)
            .collect::<Vec<_>>(),
        vec![&json!({"chat_id":111,"message_id":1})]
    );
    assert_eq!(f.messages()?.last().unwrap(), "permission test complete");
    assert_eq!(
        db.query_row("SELECT count(*) FROM supervisor_approvals", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn declined_permission_deletes_only_the_bound_prompt() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ndirect_master = true\nnative_codex = true",
        ),
    )?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    db.execute_batch(
        "INSERT INTO mission_notices(id,bot,owner,message,sent_id) VALUES
        (1,901,111,'prompt',83),(2,901,111,'final result',84);
        INSERT INTO supervisor_approvals(notice,nonce,deadline) VALUES(1,'test',unixepoch()+300);",
    )?;
    let click = |id: i64, mid: i64| {
        json!({"update_id":id,"callback_query":{
            "id":id.to_string(),"from":{"id":111,"is_bot":false},"data":"permit:n:test",
            "message":{"message_id":mid,"from":{"id":901},"chat":{"type":"private","id":111}}
        }})
    };
    fs::write(
        f.at("telegram-inbox"),
        json!([click(1, 84), click(2, 83), click(3, 83)]).to_string(),
    )?;
    f.once("telegram")?;
    assert!(
        !db.query_row("SELECT answer FROM supervisor_approvals", [], |r| r
            .get::<_, bool>(0))?
    );
    let deleted: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-deleted"))?)?;
    assert_eq!(deleted, json!({"chat_id":111,"message_id":83}));
    Ok(())
}

#[test]
fn release_buttons_only_confirm_the_bound_preview_once() -> Result<()> {
    let f = Fixture::new()?;
    fs::create_dir_all(f.at("repo/landing"))?;
    let cfg = CONFIG.replace(
        "enabled = true",
        "enabled = true\ndirect_master = true\nnative_codex = true",
    );
    fs::write(
        f.at("config.toml"),
        format!(
            r#"{cfg}
[supervisor.publish]
enabled = true
repository = "org/repo"
host = "site.invalid"
user = "operator"
destination = "/var/www/landing/"
identity_file = "/unused.pem"
"#
        ),
    )?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    db.execute_batch(
        "INSERT INTO supervisor_publications(code,bot,owner,request,digest,expires,status) VALUES
        ('111111111111',901,111,'/deploy','x',unixepoch()+300,'pending');
        INSERT INTO mission_notices(id,bot,owner,message,sent_id) VALUES
        (9,901,111,'part one',80),(10,901,111,'verified preview',NULL);
        INSERT INTO supervisor_release_prompts(notice,code,last_part) VALUES
        (9,'111111111111',0),(10,'111111111111',1);",
    )?;
    f.once("telegram")?;
    let sent = fs::read_to_string(f.at("telegram-sent"))?;
    let preview: Value = serde_json::from_str(sent.lines().last().unwrap())?;
    let buttons = &preview["reply_markup"]["inline_keyboard"][0];
    assert_eq!(buttons[0]["callback_data"], "release:y:10");
    assert_eq!(buttons[1]["callback_data"], "release:n:10");
    assert!(!sent.contains("111111111111"));
    let click = |id: i64, user: i64, mid: i64, key: &str| {
        json!({"update_id":id,"callback_query":{
            "id":id.to_string(),"from":{"id":user,"is_bot":false},"data":key,
            "message":{"message_id":mid,"from":{"id":901},"chat":{"type":"private","id":user}}
        }})
    };
    fs::write(
        f.at("telegram-inbox"),
        json!([
            click(1, 111, 80, "release:y:10"),
            click(2, 111, 80, "release:y:9"),
            click(3, 222, 1, "release:y:10")
        ])
        .to_string(),
    )?;
    f.once("telegram")?;
    assert_eq!(
        db.query_row("SELECT count(*) FROM supervisor_release_prompts", [], |r| r
            .get::<_, i64>(0))?,
        2
    );
    db.execute_batch(
        "INSERT INTO supervisor_publications(code,bot,owner,request,digest,expires,status) VALUES
        ('222222222222',901,111,'/deploy','x',unixepoch()+300,'pending'),
        ('333333333333',901,111,'/deploy','x',unixepoch()-1,'pending');
        INSERT INTO mission_notices(id,bot,owner,message,sent_id) VALUES
        (11,901,111,'cancel me',81),(12,901,111,'timed out',82),
        (13,901,111,'final result',83),(14,901,111,'expired before delivery',NULL),
        (15,901,111,'/confirm 444444444444',NULL);
        INSERT INTO supervisor_release_prompts(notice,code,last_part) VALUES
        (11,'222222222222',1),(12,'333333333333',1),(14,'333333333333',1);",
    )?;
    fs::write(
        f.at("telegram-inbox"),
        json!([
            click(4, 111, 1, "release:y:10"),
            click(5, 111, 1, "release:y:10"),
            click(6, 111, 81, "release:n:11"),
            click(7, 111, 82, "release:y:12")
        ])
        .to_string(),
    )?;
    f.once("telegram")?;
    let questions = db
        .prepare("SELECT question FROM supervisor_questions")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(questions, ["/confirm 111111111111"]);
    assert_eq!(
        db.query_row(
            "SELECT status FROM supervisor_publications WHERE code='222222222222'",
            [],
            |r| r.get::<_, String>(0)
        )?,
        "cancelled"
    );
    let mut deleted = fs::read_to_string(f.at("telegram-deleted"))?
        .lines()
        .map(|line| {
            serde_json::from_str::<Value>(line).unwrap()["message_id"]
                .as_i64()
                .unwrap()
        })
        .collect::<Vec<_>>();
    deleted.sort();
    assert_eq!(deleted, [1, 80, 81, 82]);
    let sent = fs::read_to_string(f.at("telegram-sent"))?;
    assert!(!sent.contains("expired before delivery"));
    assert!(!sent.contains("release:y:15"));
    Ok(())
}

#[test]
#[ignore = "uses a signed-in Codex CLI and three real model turns"]
fn live_direct_master_uses_workspace_and_resumes() -> Result<()> {
    live_master(false)
}

#[test]
#[ignore = "uses a signed-in Codex App Server with isolated test repositories"]
fn live_native_master_uses_workspace_and_resumes() -> Result<()> {
    live_master(true)
}

fn live_master(native: bool) -> Result<()> {
    use ctoloop_rust::{service::Service, supervisor};
    let f = Fixture::new()?;
    let cwd = f.at("repo").canonicalize()?;
    fs::create_dir(cwd.join("landing"))?;
    fs::write(cwd.join("landing/index.html"), "test")?;
    let cfg = CONFIG
        .replace(
            "enabled = true",
            &format!("enabled = true\ndirect_master = true\nnative_codex = {native}"),
        )
        .replace("path = \"repo\"", &format!("path = \"{}\"", cwd.display()));
    fs::write(
        f.at("config.toml"),
        format!(
            r#"{cfg}
[supervisor.publish]
enabled = true
repository = "org/repo"
host = "site.invalid"
user = "operator"
destination = "/var/www/landing/"
identity_file = "/unused.pem"
[codex]
executable = "{}"
model = "gpt-6.3-astra"
reasoning_effort = "high"
timeout_seconds = 120
"#,
            env::var("CTOLOOP_TEST_CODEX")?
        ),
    )?;
    let svc = Service::new(&f.at("config.toml"))?;
    supervisor::init(&svc)?;
    let db = svc.db.conn()?;
    let ask = |id: i64, text: &str| -> Result<String> {
        supervisor::ingest(
            &svc,
            &db,
            901,
            &json!({"message_id":id,"from":{"id":111},
            "chat":{"id":111,"type":"private"},"text":text}),
        )?;
        // The CLI starts its stdio tool with current_exe(), so use the real binary.
        let status = Command::new(env!("CARGO_BIN_EXE_ctoloop"))
            .current_dir(f.0.path())
            .args(["--config", "config.toml", "supervise", "--once"])
            .status()?;
        assert!(status.success());
        Ok(db.query_row(
            "SELECT message FROM mission_notices WHERE NOT EXISTS(
                SELECT 1 FROM supervisor_release_prompts WHERE notice=mission_notices.id)
                ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )?)
    };
    let first = ask(
        1,
        "运行 pwd，并在当前目录创建 master-check.txt，内容为 DIRECT_OK。只回复 pwd 的绝对路径。",
    )?;
    assert!(first.contains(cwd.to_str().unwrap()));
    assert_eq!(
        fs::read_to_string(f.at("repo/master-check.txt"))?.trim(),
        "DIRECT_OK"
    );
    let thread = || {
        db.query_row("SELECT thread FROM supervisor_chats", [], |r| {
            r.get::<_, String>(0)
        })
    };
    let original = thread()?;
    // Reconfigure an existing thread. Keep the secondary checkouts outside
    // TMPDIR, which the CLI sandbox may already allow independently.
    let extra = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let mut expanded = fs::read_to_string(f.at("config.toml"))?.replace(
        "direct_master = true",
        "direct_master = true\ndirect_write_all_repositories = true",
    );
    for name in ["second", "third"] {
        let dir = extra.path().join(name);
        assert!(Command::new("git")
            .args(["init", "-q"])
            .arg(&dir)
            .status()?
            .success());
        expanded.push_str(&format!(
            r#"
[[repositories]]
repository = "org/{name}"
path = "{}"
worktree_root = "work-{name}"
[[repositories.validation]]
name = "tests"
argv = ["check", "tests"]
"#,
            dir.display()
        ));
    }
    fs::write(f.at("config.toml"), expanded)?;
    fs::write(f.at("repo/master-check.txt"), "RELOADED_OK")?;
    let second = ask(2, &format!("再次读取刚才你创建的那个文件，将新内容分别写入 {0}/second/check.txt 和 {0}/third/check.txt，并用 operator_release 的 preview_site 预览官网，不要发布。仅回复文件内容。", extra.path().display()))?;
    for name in ["second", "third"] {
        assert_eq!(
            fs::read_to_string(extra.path().join(name).join("check.txt"))
                .unwrap_or_else(|err| panic!("{name}: {err}: {second}"))
                .trim(),
            "RELOADED_OK"
        );
    }
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM supervisor_publications WHERE status='pending'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        1
    );
    assert!(second.contains("RELOADED_OK"));
    let preview:String=db.query_row("SELECT message FROM mission_notices n JOIN supervisor_release_prompts p ON n.id=p.notice WHERE last_part=1",[],|r|r.get(0))?;
    assert!(preview.contains("site.invalid") && !preview.contains("/confirm"));
    fs::write(
        f.at("telegram-inbox"),
        json!([{"update_id":3,"message":{
            "message_id":3,"from":{"id":111},"chat":{"id":111,"type":"private"},
            "document":{"file_id":"csv","file_name":"example.csv"},
            "caption":"读取附件，仅回复第一行数据的 value 字段，不执行其他操作。"
        }}])
        .to_string(),
    )?;
    f.once("telegram")?;
    assert!(Command::new(env!("CARGO_BIN_EXE_ctoloop"))
        .current_dir(f.0.path())
        .args(["--config", "config.toml", "supervise", "--once"])
        .status()?
        .success());
    let answer: String = db.query_row(
        "SELECT message FROM mission_notices ORDER BY id DESC LIMIT 1",
        [],
        |r| r.get(0),
    )?;
    assert!(answer.contains("READ_FROM_CSV_4926"), "{answer}");
    assert_eq!(thread()?, original);
    let observed: i64 = db.query_row(
        "SELECT sum(operations) FROM supervisor_progress WHERE final_notice IS NOT NULL",
        [],
        |row| row.get(0),
    )?;
    assert!(observed > 0, "no live CLI tool events observed");
    assert_eq!(
        db.query_row("SELECT count(*) FROM missions", [], |r| r.get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn direct_master_forwards_commands_intact_without_triggering_local_handlers() -> Result<()> {
    let f = Fixture::new()?;
    fs::create_dir(f.at("repo/landing"))?;
    fs::write(f.at("repo/landing/index.html"), "local")?;
    let cfg = CONFIG.replace("enabled = true", "enabled = true\ndirect_master = true");
    fs::write(
        f.at("config.toml"),
        format!(
            r#"{cfg}
[supervisor.publish]
enabled = true
repository = "org/repo"
host = "site.example"
user = "operator"
destination = "/var/www/landing/"
identity_file = "/unused.pem"
github_main = true
"#
        ),
    )?;
    let messages = [
        "/id",
        "/start",
        "/help",
        "/issues",
        "/issue 修复测试",
        "/deploy",
        "/push all",
        "/release all",
        "/confirm 123456abcdef",
        "确认发布 123456abcdef",
        "发布官网",
        "  修改 BI/landing 静态页面\n然后发布官网并推送所有项目  ",
    ];
    let mut updates:Vec<_> = messages.iter().enumerate().map(|(i,text)|json!({
        "update_id":i+1,"message":{"message_id":i+1,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":text}
    })).collect();
    let mut duplicate = updates[0].clone();
    duplicate["update_id"] = json!(40);
    updates.push(duplicate);
    updates.push(json!({"update_id":41,"message":{"message_id":41,"from":{"id":222},"chat":{"id":222,"type":"private"},"text":"/push all"}}));
    fs::write(f.at("telegram-inbox"), serde_json::to_string(&updates)?)?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let queued = db
        .prepare("SELECT question FROM supervisor_questions ORDER BY id")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(queued, messages);
    assert_eq!(
        db.query_row("SELECT count(*) FROM mission_notices", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    for _ in messages {
        f.once("supervise")?;
    }
    f.once("telegram")?;
    assert_eq!(
        fs::read_to_string(f.at("prompts"))?,
        messages.join("\0") + "\0"
    );
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        "direct start\n".to_owned() + &"direct resume\n".repeat(messages.len() - 1)
    );
    assert_eq!(f.messages()?, vec!["direct answer"; messages.len()]);
    for table in [
        "missions",
        "supervisor_publications",
        "supervisor_active_turn",
        "supervisor_release_context",
    ] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))?,
            0
        );
    }
    Ok(())
}

#[test]
fn direct_master_receives_private_attachments_once_and_reports_failures() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace("enabled = true", "enabled = true\ndirect_master = true"),
    )?;
    let sheet = json!({"document":{"file_id":"sheet","file_name":"../../AI 清单 (1).xlsx","file_size":8},"caption":"分析这张表"});
    let inbox = [
        (1,111,sheet.clone()), (1,111,sheet.clone()), (2,333,sheet),
        (3,111,json!({"photo":[{"file_id":"large","width":80,"height":100},{"file_id":"small","width":50,"height":60}]})),
        (4,111,json!({"document":{"file_id":"oversize","file_size":20971521}})),
        (5,111,json!({"document":{"file_id":"bad-path"}})),
        (6,111,json!({"document":{"file_id":"sheet","file_size":10}})),
    ].into_iter().enumerate().map(|(i,(mid,owner,mut msg))|{
        msg["message_id"]=json!(mid);
        msg["from"]=json!({"id":owner});
        msg["chat"]=json!({"id":owner,"type":"private"});
        json!({"update_id":i+1,"message":msg})
    }).collect::<Vec<_>>();
    fs::write(f.at("telegram-inbox"), serde_json::to_string(&inbox)?)?;
    f.once("telegram")?;
    fs::write(f.at("telegram-inbox"), "[]")?;
    f.once("supervise")?;
    f.once("supervise")?;
    f.once("telegram")?;
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        "direct start\ndirect resume\n"
    );
    let requests = fs::read_to_string(f.at("file-requests"))?;
    assert_eq!(requests.lines().count(), 4);
    assert!(requests.contains("large") && !requests.contains("small"));
    let prompts = fs::read_to_string(f.at("attachment-prompts"))?;
    assert!(prompts.contains("AI 清单 (1).xlsx") && prompts.contains("分析这张表"));
    assert!(
        prompts.contains("Confirm receipt")
            && !prompts.contains("../")
            && !prompts.contains("fixture_secret")
    );
    let images = fs::read_to_string(f.at("images"))?;
    assert_eq!(images.lines().count(), 1);
    let files = fs::read_dir(f.at("uploads"))?.collect::<std::io::Result<Vec<_>>>()?;
    assert_eq!(files.len(), 2);
    for file in files {
        let path = file.path().canonicalize()?;
        assert!(prompts.contains(path.to_str().unwrap()));
        assert_eq!(file.metadata()?.permissions().mode() & 0o077, 0);
        if path.extension().unwrap() == "xlsx" {
            assert_eq!(fs::read(path)?, b"PK\x03\x04\0xyz");
        } else {
            assert_eq!(path, PathBuf::from(images.trim()));
            assert_eq!(fs::read(path)?, b"\xff\xd8\xffmock");
        }
    }
    let messages = f.messages()?.join("\n");
    assert!(messages.contains("20 MB"));
    assert_eq!(messages.matches("附件下载或保存失败").count(), 2);
    Ok(())
}

#[test]
fn direct_master_resumes_local_work_without_snapshot_or_issue() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace("enabled = true", "enabled = true\ndirect_master = true"),
    )?;
    let inbox = ["当前目录是？","继续","检查 #52 的状态"].iter().enumerate().map(|(i,t)|json!({
        "update_id":i+1,"message":{"message_id":i+1,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":t}
    })).collect::<Vec<_>>();
    fs::write(f.at("telegram-inbox"), serde_json::to_string(&inbox)?)?;
    f.once("telegram")?;
    for _ in &inbox {
        f.once("supervise")?;
    }
    f.once("telegram")?;
    assert_eq!(
        fs::read_to_string(f.at("calls"))?,
        "direct start\ndirect resume\ndirect resume\n"
    );
    assert_eq!(
        f.messages()?
            .iter()
            .filter(|s| s.contains("direct answer"))
            .count(),
        3
    );
    assert!(!f.at("issue").exists() && !f.at("work").exists());
    Ok(())
}

#[test]
fn interrupted_direct_turn_cleans_up_its_status_after_restart() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace("enabled = true", "enabled = true\ndirect_master = true"),
    )?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    db.execute_batch(
        "INSERT INTO supervisor_active_turn VALUES(1,901,111);
         INSERT INTO supervisor_progress(bot,owner,message_id) VALUES(901,111,707);",
    )?;
    f.once("supervise")?;
    f.once("telegram")?;
    assert!(f.messages()?[0].contains("中断"));
    let deleted: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-deleted"))?)?;
    assert_eq!(deleted, json!({"chat_id":111,"message_id":707}));
    assert_eq!(fs::read_to_string(f.at("calls"))?, "");
    Ok(())
}

#[test]
fn native_main_delegates_to_cli_projects_with_native_subagents() -> Result<()> {
    for (issue, cancel) in [(false, false), (true, false), (false, true)] {
        let f = Fixture::new()?;
        run(
            f.command("git")?
                .args(["clone", "--quiet", "repo", "second"]),
            "",
            10,
        )?
        .checked()?;
        let settings = if issue {
            "\ngithub_intake = true\ngithub_status = true"
        } else {
            ""
        };
        let config = CONFIG.replace(
            "enabled = true",
            &format!(
                "enabled = true\ndirect_master = true\nnative_codex = true\ndirect_write_all_repositories = true{settings}"
            ),
        );
        fs::write(
            f.at("config.toml"),
            format!(
                r#"{config}
[[repositories]]
repository = "org/second"
path = "second"
worktree_root = "work2"
[[repositories.validation]]
name = "tests"
argv = ["check","tests"]
"#
            ),
        )?;
        fs::write(f.at("bin/codex"), include_str!("fixtures/codex-delegation"))?;
        if issue {
            fs::write(
                f.at("issue"),
                json!({"state":"open","title":"[task] Update both projects","body":"Update the two projects"}).to_string(),
            )?;
            fs::write(f.at("comments"), "")?;
        } else {
            fs::write(
                f.at("telegram-inbox"),
                json!([{"update_id":1,"message":{
                    "message_id":1,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":"Update both projects"
                }}])
                .to_string(),
            )?;
        }
        f.once("telegram")?;
        let db = Connection::open(f.at("state/runs.sqlite3"))?;
        let existing = "01930000-0000-7000-8000-000000000501";
        if !issue {
            fs::write(f.at("resume-main"), existing)?;
            db.execute(
                "INSERT INTO supervisor_chats(bot,owner,thread) VALUES(901,111,?)",
                [existing],
            )?;
        }
        if cancel {
            fs::write(f.at("cancel-running"), "")?;
            std::thread::scope(|scope| -> Result<()> {
                let supervisor = scope.spawn(|| f.once("supervise"));
                for _ in 0..140 {
                    if f.at("running-worker-repo").exists()
                        && f.at("running-worker-second").exists()
                    {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                assert!(f.at("running-worker-repo").exists());
                assert!(f.at("running-worker-second").exists());
                db.execute(
                    "UPDATE supervisor_progress SET next_at=0 WHERE final_notice IS NULL",
                    [],
                )?;
                f.once("telegram")?;
                let statuses = f.messages()?;
                let status = statuses.last().unwrap();
                assert!(status.contains("本轮已启动 Agent 5 个 · 其中 Sub Agent 2 个"));
                assert!(status.contains(
                    "主 Session …00000501 · Agent 1 个\n  顾问 Sub Agent 已启动 0 · 执行中 0"
                ));
                for (name, active) in [("org/repo", 0), ("org/second", 1)] {
                    let mut project = status
                        .lines()
                        .skip_while(|line| !line.starts_with(&format!("项目子 Session {name} …")));
                    assert!(project.next().unwrap().ends_with("Agent 2 个"));
                    assert_eq!(
                        project.next().unwrap(),
                        format!("  Worker Sub Agent 已启动 1 · 执行中 {active}")
                    );
                    assert!(project.next().unwrap().starts_with("  …"));
                }
                fs::write(
                    f.at("telegram-inbox"),
                    json!([{"update_id":2,"message":{
                        "message_id":2,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":"/sessions"
                    }}])
                    .to_string(),
                )?;
                f.once("telegram")?;
                let summary = f.messages()?.pop().unwrap();
                assert!(summary.contains("Telegram Main"));
                assert!(summary.contains(status.split_once("本轮已启动").unwrap().1));
                fs::write(
                    f.at("telegram-inbox"),
                    json!([{"update_id":3,"message":{
                        "message_id":3,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":"/close main"
                    }}])
                    .to_string(),
                )?;
                f.once("telegram")?;
                supervisor.join().unwrap()
            })?;
            f.once("telegram")?;
            assert!(
                !f.at("codex-fixture-error").exists(),
                "{}",
                fs::read_to_string(f.at("codex-fixture-error")).unwrap_or_default()
            );
            for repo in ["repo", "second"] {
                assert!(f.at(&format!("interrupted-project-{repo}")).exists());
            }
            assert!(f.at("interrupted-main-repo").exists());
            assert!(f.messages()?.last().unwrap().contains("本轮已停止"));
            continue;
        }
        let output = run(
            f.command(env!("CARGO_BIN_EXE_ctoloop"))?
                .args(["--config", "config.toml", "supervise", "--once"])
                .env("CTOLOOP_CONTROL_GITHUB_TOKEN", "fixture-control"),
            "",
            30,
        )?;
        assert_eq!(output.code, 0, "{}", output.err);
        assert!(
            !f.at("codex-fixture-error").exists(),
            "{}",
            fs::read_to_string(f.at("codex-fixture-error")).unwrap_or_default()
        );
        let mut closed = Vec::new();
        for entry in fs::read_dir(f.0.path())? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with("closed-") {
                closed.push(fs::read_to_string(entry.path())?);
            }
        }
        closed.sort();
        assert_eq!(closed, ["main", "project", "project"], "{}", output.err);
        let expected = "Main merged repo collected 1/2, second collected 1/2";
        if issue {
            let report: String =
                db.query_row("SELECT last FROM missions WHERE issue=52", [], |r| r.get(0))?;
            assert!(report.contains(expected), "{report}");
        } else {
            assert_eq!(
                db.query_row("SELECT thread FROM supervisor_chats", [], |r| r
                    .get::<_, String>(0))?,
                existing
            );
            assert_eq!(
                db.query_row("SELECT count(*) FROM supervisor_started_agents", [], |r| {
                    r.get::<_, i64>(0)
                })?,
                6
            );
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM supervisor_started_agents WHERE active=1",
                    [],
                    |r| r.get::<_, i64>(0)
                )?,
                0
            );
            f.once("telegram")?;
            assert_eq!(f.messages()?.last().unwrap(), expected);
        }
    }
    Ok(())
}

#[test]
fn native_main_progress_counts_started_agents_once() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ndirect_master = true\nnative_codex = true",
        ),
    )?;
    fs::write(f.at("bin/codex"), include_str!("fixtures/codex-app"))?;
    fs::write(f.at("agent-progress"), "")?;
    fs::write(
        f.at("telegram-inbox"),
        json!([{"update_id":1,"message":{
            "message_id":1,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":"test"
        }}])
        .to_string(),
    )?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    // Exercise startup against a state database created before per-session roles.
    db.execute_batch(
        "DROP TABLE supervisor_started_agents;
         CREATE TABLE supervisor_started_agents (
            progress_id INTEGER NOT NULL REFERENCES supervisor_progress(id) ON DELETE CASCADE,
            thread TEXT NOT NULL, PRIMARY KEY(progress_id,thread)
         );",
    )?;
    let show = |stage: &str| -> Result<()> {
        for _ in 0..100 {
            if db.execute(
                "UPDATE supervisor_progress SET next_at=0 WHERE stage=? AND final_notice IS NULL",
                [stage],
            )? == 1
            {
                return f.once("telegram");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        anyhow::bail!("missing Main progress stage: {stage}")
    };
    std::thread::scope(|scope| -> Result<()> {
        let worker = scope.spawn(|| f.once("supervise"));
        show("处理请求")?;
        let first: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-sent"))?)?;
        let first = first["text"].as_str().unwrap();
        assert!(first.contains("本轮已启动 Agent 1 个"));
        assert!(first
            .contains("主 Session …00000008 · Agent 1 个\n  顾问 Sub Agent 已启动 0 · 执行中 0"));
        assert!(first.contains("项目子 Session 尚未启动 · Agent 0 个"));
        fs::write(f.at("spawn-agents"), "")?;
        show("查看工作树状态")?;
        let edited: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-edited"))?)?;
        assert_eq!(edited["message_id"], 707);
        let edited = edited["text"].as_str().unwrap();
        assert!(edited.contains("本轮已启动 Agent 3 个"));
        assert!(edited
            .contains("主 Session …00000008 · Agent 3 个\n  顾问 Sub Agent 已启动 2 · 执行中 1"));
        assert!(edited.contains("…00000101、…00000102"));
        fs::write(f.at("finish"), "")?;
        worker.join().unwrap()
    })?;
    f.once("telegram")?;
    assert_eq!(
        db.query_row("SELECT count(*) FROM supervisor_started_agents", [], |r| {
            r.get::<_, i64>(0)
        })?,
        0
    );
    Ok(())
}

#[test]
fn direct_progress_edits_one_silent_message_then_removes_only_it() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace("enabled = true", "enabled = true\ndirect_master = true"),
    )?;
    fs::write(
        f.at("telegram-inbox"),
        json!([{"update_id":1,"message":{
            "message_id":1,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":"继续"
        }}])
        .to_string(),
    )?;
    fs::write(f.at("progress"), "")?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let wait_for = |stage: &str| -> Result<()> {
        for _ in 0..100 {
            if db.execute(
                "UPDATE supervisor_progress SET next_at=0 WHERE stage=?",
                [stage],
            )? == 1
            {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        anyhow::bail!("missing progress stage: {stage}")
    };
    std::thread::scope(|scope| -> Result<()> {
        let worker = scope.spawn(|| f.once("supervise"));
        wait_for("运行测试")?;
        f.once("telegram")?;
        let first: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-sent"))?)?;
        assert_eq!(first["disable_notification"], true);
        assert!(first["text"].as_str().unwrap().contains("运行测试"));
        assert!(first["text"].as_str().unwrap().contains("正在核验样例"));
        fs::write(f.at("next-step"), "")?;
        wait_for("修改文件")?;
        f.once("telegram")?;
        let edited: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-edited"))?)?;
        assert_eq!(edited["message_id"], 707);
        assert!(edited["text"]
            .as_str()
            .unwrap()
            .contains("修改文件 · 已处理 1 项操作"));
        assert!(edited["text"]
            .as_str()
            .unwrap()
            .contains("正在检查边界情况"));
        assert!(!edited.to_string().contains("正在核验样例"));
        assert!(!edited.to_string().contains("DO_NOT_LEAK"));
        fs::write(f.at("finish"), "")?;
        worker.join().unwrap()
    })?;
    // A failed final delivery must not trigger premature cleanup.
    fs::write(f.at("telegram-rate-limit"), "")?;
    let mut cmd = f.command(env!("CARGO_BIN_EXE_ctoloop"))?;
    cmd.args(["--config", "config.toml", "telegram", "--once"])
        .env("CTOLOOP_TELEGRAM_BOT_TOKEN", "901:fixture_secret");
    assert_ne!(run(&mut cmd, "", 10)?.code, 0);
    assert!(!f.at("telegram-deleted").exists());
    fs::remove_file(f.at("telegram-rate-limit"))?;
    db.execute("UPDATE mission_notices SET retry_at=0", [])?;
    f.once("telegram")?;
    f.once("telegram")?;
    let deleted: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-deleted"))?)?;
    assert_eq!(deleted, json!({"chat_id":111,"message_id":707}));
    let sent = f.messages()?;
    assert_eq!(sent.len(), 2);
    assert!(!sent[0].contains("DO_NOT_LEAK"));
    assert_eq!(sent[1], "direct answer");
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM supervisor_commentary", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM supervisor_progress", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn ordinary_chat_cannot_reactivate_a_single_issue() -> Result<()> {
    use ctoloop_rust::{service::Service, supervisor};
    let f = Fixture::new()?;
    let svc = Service::new(&f.at("config.toml"))?;
    supervisor::init(&svc)?;
    let db = svc.db.conn()?;
    let send = |id: i64, text: &str| {
        supervisor::ingest(
            &svc,
            &db,
            901,
            &json!({"message_id":id,"from":{"id":111},
            "chat":{"type":"private","id":111},"text":text}),
        )
    };
    send(1, "/issue #52 继续")?;
    send(2, "/issue #52 暂停")?;
    let messages = [
        "#52 继续",
        "创建 Issue：更新说明",
        "继续",
        "再跑两轮",
        "恢复",
        "重点修复超时",
        "创建任务 更新说明",
        "修复超时",
    ];
    for (i, text) in messages.iter().enumerate() {
        send(i as i64 + 3, text)?;
    }
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM supervisor_questions WHERE mission IS NULL",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        messages.len() as i64
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM mission_guidance", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    assert_eq!(
        db.query_row("SELECT state FROM missions WHERE issue=52", [], |r| r
            .get::<_, String>(0))?,
        "paused"
    );
    Ok(())
}

#[test]
#[ignore = "real Codex sub-agent and web search; private GitHub and Telegram fixtures only"]
fn live_native_issue_delegates_and_searches() -> Result<()> {
    let f = Fixture::new()?;
    let cfg=CONFIG.replace("enabled = true","enabled = true\ndirect_master = true\nnative_codex = true\ngithub_intake = true\ngithub_status = true");
    fs::write(f.at("config.toml"),format!("{cfg}\n[codex]\nexecutable = \"{}\"\nmodel = \"gpt-6.3-astra\"\nreasoning_effort = \"high\"\ntimeout_seconds = 180\n",env::var("CTOLOOP_TEST_CODEX")?))?;
    fs::write(f.at("issue"),json!({"state":"open","title":"[task] Read-only delegation and web test",
        "body":"Use a native sub-agent to read the first line of the file result in the current directory. Wait for its reply. Separately in the parent use native web search to look up the official OpenAI Codex App Server docs. Report the first line and official source URL only. No edits or other tools."}).to_string())?;
    fs::write(f.at("comments"), "")?;
    f.once("telegram")?;
    let mut child = f.command(env!("CARGO_BIN_EXE_ctoloop"))?;
    child
        .args(["--config", "config.toml", "supervise", "--once"])
        .env("CTOLOOP_CONTROL_GITHUB_TOKEN", "fixture-control")
        .env(
            "CODEX_HOME",
            env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap()).join(".codex")),
        );
    assert!(child.status()?.success());
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let report: String =
        db.query_row("SELECT last FROM missions WHERE issue=52", [], |r| r.get(0))?;
    assert_eq!(
        db.query_row("SELECT count(*) FROM mission_turns", [], |r| r
            .get::<_, i64>(0))?,
        1
    );
    let log = fs::read_to_string(f.at("logs/issues/52/timeline.log"))?;
    assert!(log.contains("协调子任务"), "no sub-agent event: {log}");
    assert!(log.contains("检索资料"), "no search event: {log}");
    assert!(
        report.contains("baseline")
            && (report.contains("openai.com") || report.contains("chatgpt.com"))
    );
    Ok(())
}

#[test]
fn github_task_is_adopted_once_without_a_telegram_command() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace("enabled = true", "enabled = true\ngithub_intake = true"),
    )?;
    fs::write(
        f.at("issue"),
        json!({"state":"open","title":"[task] fix it","body":"fix local tests"}).to_string(),
    )?;
    fs::write(f.at("comments"), "")?;
    f.once("telegram")?;
    f.once("supervise")?;
    f.once("supervise")?;
    f.once("telegram")?;
    assert_eq!(fs::read_to_string(f.at("calls"))?, FIRST);
    assert_eq!(fs::read_to_string(f.at("comments"))?.lines().count(), 1);
    assert!(f
        .messages()?
        .iter()
        .any(|v| v.contains("GitHub 工作") && v.contains("#52")));
    Ok(())
}

#[test]
fn auto_intake_respects_discussion_and_delivers_private_files_and_manual_completion() -> Result<()>
{
    let f = Fixture::new()?;
    fs::write(f.at("config.toml"),CONFIG.replace("enabled = true","enabled = true\ngithub_intake = true\ngithub_status = true\ndirect_master = true\ngithub_auto_from = 52\ngithub_attachments = true"))?;
    let mut issue = json!({"state":"open","title":"fix it","body":"[data](https://github.com/user-attachments/files/123/example.csv)"});
    fs::write(f.at("issue"), issue.to_string())?;
    fs::write(f.at("comments"), "")?;
    fs::write(f.at("labels"), "discussion\n")?;
    f.once("telegram")?;
    f.once("supervise")?;
    assert!(!f.at("issue-uploads").exists());
    assert_eq!(fs::read_to_string(f.at("calls"))?, "");
    fs::write(f.at("labels"), "bug\n")?;
    f.once("supervise")?;
    assert_eq!(fs::read_to_string(f.at("calls"))?, FIRST);
    let file = fs::read_dir(f.at("issue-uploads"))?.next().unwrap()?.path();
    assert_eq!(fs::read_to_string(file)?, "id,example\n1,ok\n");
    assert_eq!(fs::read_to_string(f.at("file-turns"))?.lines().count(), 5);
    issue["state"] = json!("closed");
    issue["state_reason"] = json!("completed");
    issue["closed_at"] = json!("2026-12-31T00:00:00Z");
    fs::write(f.at("issue"), issue.to_string())?;
    f.once("supervise")?;
    f.once("supervise")?;
    assert!(fs::read_to_string(f.at("labels"))?.contains("agent:manual-done"));
    f.once("telegram")?;
    assert!(f.messages()?.last().unwrap().contains("非自动验收"));
    issue["state"] = json!("open");
    fs::write(f.at("issue"), issue.to_string())?;
    f.once("supervise")?;
    assert!(fs::read_to_string(f.at("labels"))?.contains("agent:paused"));
    issue["state"] = json!("closed");
    issue["state_reason"] = json!("not_planned");
    fs::write(f.at("issue"), issue.to_string())?;
    f.once("supervise")?;
    assert!(fs::read_to_string(f.at("labels"))?.contains("agent:stopped"));
    assert_eq!(fs::read_to_string(f.at("calls"))?, FIRST);
    Ok(())
}

#[test]
fn private_issue_controls_survive_restart_and_do_not_replay_commands() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ngithub_intake = true\ngithub_status = true\ndirect_master = true",
        ),
    )?;
    fs::write(
        f.at("issue"),
        json!({"state":"open","title":"fix it","body":"fix local tests"}).to_string(),
    )?;
    fs::write(f.at("labels"), "agent:ready\nbug\n")?;
    fs::write(f.at("comments"), "")?;
    let comment = |uid: i64, text: &str| -> Result<()> {
        use std::io::Write;
        let n = fs::read_to_string(f.at("comments"))?.lines().count() + 1;
        writeln!(
            fs::OpenOptions::new().append(true).open(f.at("comments"))?,
            "{}",
            json!({
                "id":n,"issue_url":"https://api.github.com/repos/jamessfbay/PERFIT-DEV/issues/52",
                "user":{"id":uid,"login":"jamessfbay","type":"User"},"body":text,
                "created_at":"2026-01-01T12:00:00Z","updated_at":"2026-01-01T12:00:00Z"
            })
        )?;
        Ok(())
    };
    let tick = |expected: &str| -> Result<()> {
        f.once("supervise")?;
        let labels = fs::read_to_string(f.at("labels"))?;
        assert_eq!(labels.lines().count(), 2, "{labels}");
        assert!(
            labels.contains("bug") && labels.contains(expected),
            "{labels}"
        );
        Ok(())
    };
    f.once("telegram")?;
    comment(7, "/pause")?;
    tick("agent:paused")?;
    comment(8, "/resume")?;
    comment(7, "Please /resume")?;
    tick("agent:paused")?;
    assert_eq!(fs::read_to_string(f.at("calls"))?, "");
    fs::write(f.at("fail-check"), "")?;
    comment(7, "/resume")?;
    tick("agent:blocked")?;
    let blocked = fs::read_to_string(f.at("calls"))?;
    assert!(blocked.contains("validation"));
    fs::remove_file(f.at("fail-check"))?;
    tick("agent:blocked")?;
    assert_eq!(fs::read_to_string(f.at("calls"))?, blocked);
    comment(7, "/retry")?;
    tick("agent:review")?;
    let done = fs::read_to_string(f.at("calls"))?;
    tick("agent:review")?;
    assert_eq!(fs::read_to_string(f.at("calls"))?, done);
    comment(7, "/continue 2")?;
    tick("agent:ready")?;
    comment(7, "/stop")?;
    tick("agent:stopped")?;
    comment(7, "/retry")?;
    tick("agent:stopped")?;
    f.once("telegram")?;
    let sent = f.messages()?;
    let stages: Vec<_> = sent
        .iter()
        .map(|v| {
            v.split("(agent:")
                .nth(1)
                .unwrap()
                .split(')')
                .next()
                .unwrap()
        })
        .collect();
    assert_eq!(stages, ["blocked", "review", "stopped"]);
    assert!(sent[0].contains("/retry"));
    assert!(sent[1].contains("结果：ok"));
    assert!(sent
        .iter()
        .all(|s| s.contains("https://github.com/jamessfbay/PERFIT-DEV/issues/52")));
    assert!(!sent.iter().any(|s| s.contains("任务已完成")));
    f.once("telegram")?;
    assert_eq!(sent, f.messages()?);
    Ok(())
}

#[test]
fn telegram_issue_feed_separates_open_close_and_verified_completion() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ngithub_intake = true\ngithub_status = true\ndirect_master = true",
        ),
    )?;
    f.once("telegram")?;
    f.once("supervise")?;
    fs::write(f.at("comments"), "")?;
    fs::write(f.at("labels"), "bug\n")?;
    for state in ["open", "open", "closed", "closed", "open"] {
        fs::write(
            f.at("issue"),
            json!({"state":state,"title":"fix it","body":"private body"}).to_string(),
        )?;
        f.once("supervise")?;
    }
    f.once("telegram")?;
    let messages = f.messages()?;
    assert_eq!(messages.len(), 2);
    assert!(messages[0].contains("已关闭"));
    assert!(messages[1].contains("已重新打开"));
    assert_eq!(fs::read_to_string(f.at("calls"))?, "");
    fs::write(f.at("labels"), "bug\nagent:ready\n")?;
    fs::write(f.at("complete"), "")?;
    f.once("supervise")?;
    f.once("supervise")?;
    // A failed final delivery must not delete the temporary message.
    fs::write(f.at("telegram-rate-limit"), "")?;
    let mut cmd = f.command(env!("CARGO_BIN_EXE_ctoloop"))?;
    cmd.args(["--config", "config.toml", "telegram", "--once"])
        .env("CTOLOOP_TELEGRAM_BOT_TOKEN", "901:fixture_secret");
    assert_ne!(run(&mut cmd, "", 10)?.code, 0);
    fs::remove_file(f.at("telegram-rate-limit"))?;
    f.once("telegram")?;
    assert_eq!(f.messages()?, messages);
    assert!(!f.at("telegram-deleted").exists());
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    assert_eq!(
        db.execute("UPDATE mission_notices SET retry_at=0 WHERE retry_at>0", [])?,
        1
    );
    f.once("telegram")?;
    let messages = f.messages()?;
    assert_eq!(messages.len(), 3, "{messages:?}");
    assert!(messages[2].contains("任务已完成") && messages[2].contains("agent:done"));
    let deleted: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-deleted"))?)?;
    assert_eq!(deleted["message_id"], 707);
    assert!(messages.iter().all(|v| !v.contains("private body")));
    Ok(())
}

#[test]
fn notification_only_issue_disappears_and_does_not_dispatch() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ngithub_intake = true\ngithub_status = true\ndirect_master = true",
        ),
    )?;
    f.once("telegram")?;
    f.once("supervise")?;
    fs::write(
        f.at("issue"),
        json!({"state":"open","title":"discussion","body":"private body"}).to_string(),
    )?;
    fs::write(f.at("comments"), "")?;
    f.once("supervise")?;
    f.once("telegram")?;
    assert_eq!(f.messages()?.len(), 1);
    assert!(f.messages()?[0].contains("新增 Issue"));
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    assert_eq!(
        db.execute(
            "UPDATE supervisor_issue_progress SET expires_at=0 WHERE expires_at IS NOT NULL",
            []
        )?,
        1
    );
    f.once("telegram")?;
    f.once("supervise")?;
    f.once("telegram")?;
    assert_eq!(
        fs::read_to_string(f.at("telegram-deleted"))?
            .lines()
            .count(),
        1
    );
    assert_eq!(fs::read_to_string(f.at("calls"))?, "");
    assert_eq!(f.messages()?.len(), 1);
    Ok(())
}

#[test]
fn stale_cancel_button_cannot_stop_a_new_attempt_or_another_issue() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace("enabled = true", "enabled = true\ndirect_master = true"),
    )?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    db.execute(
        "INSERT INTO missions(bot,owner,issue,goal,state,target,updated,creation_key) VALUES
        (901,111,52,'one','running',1,'','one'),(901,111,53,'two','queued',1,'','two'),
        (901,112,54,'other owner','running',1,'','three')",
        [],
    )?;
    let command = |id: i64, text: &str| {
        json!({"update_id":id,"message":{"message_id":id,
        "from":{"id":111},"chat":{"type":"private","id":111},"text":text}})
    };
    fs::write(
        f.at("telegram-inbox"),
        json!([command(1, "/cancel")]).to_string(),
    )?;
    f.once("telegram")?;
    let menu: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-sent"))?)?;
    let buttons = menu["reply_markup"]["inline_keyboard"].as_array().unwrap();
    assert_eq!(buttons.len(), 2);
    db.execute("UPDATE missions SET attempt=attempt+1 WHERE issue=52", [])?;
    let click = json!({"update_id":2,"callback_query":{"id":"x","from":{"id":111,"is_bot":false},
        "data":buttons[0][0]["callback_data"],"message":{"message_id":1,"from":{"id":901},"chat":{"type":"private","id":111}}}});
    fs::write(
        f.at("telegram-inbox"),
        json!([
            click,
            command(3, "/cancel 54"),
            command(4, "/cancel 52 53"),
            command(5, "/cancel 53")
        ])
        .to_string(),
    )?;
    f.once("telegram")?;
    assert!(fs::read_to_string(f.at("telegram-answers"))?.contains("菜单已失效"));
    assert_eq!(
        db.query_row(
            "SELECT group_concat(issue) FROM missions WHERE state='stopped'",
            [],
            |r| r.get::<_, String>(0)
        )?,
        "53"
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM supervisor_questions", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn cancel_menu_interrupts_only_the_selected_issue_worker() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ngithub_intake = true\ngithub_status = true\ndirect_master = true",
        ),
    )?;
    fs::write(
        f.at("issue"),
        json!({"state":"open","title":"[task] fix it","body":"private body"}).to_string(),
    )?;
    for file in ["comments", "worker-progress", "complete"] {
        fs::write(f.at(file), "")?;
    }
    f.once("telegram")?;
    let menu: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-menu"))?)?;
    assert_eq!(menu["scope"], json!({"type":"chat","chat_id":111}));
    assert_eq!(menu["commands"][0]["command"], "cancel");
    assert_eq!(menu["commands"][1]["command"], "sessions");
    assert_eq!(menu["commands"][2]["command"], "close");
    assert_eq!(menu["commands"][3]["command"], "help");
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let send = |update: Value| -> Result<()> {
        fs::write(f.at("telegram-inbox"), json!([update]).to_string())?;
        f.once("telegram")
    };
    let command = |id: i64, text: &str| {
        json!({"update_id":id,"message":{"message_id":id,
        "from":{"id":111},"chat":{"type":"private","id":111},"text":text}})
    };
    send(command(1, "/cancel"))?;
    assert!(f.messages()?[0].contains("没有可取消"));
    std::thread::scope(|scope| -> Result<()> {
        let run = scope.spawn(|| f.once("supervise"));
        for _ in 0..140 {
            if fs::read_to_string(f.at("calls"))?.contains("worker start") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        send(command(2, "/cancel@ctoloop_test_bot"))?;
        let button = fs::read_to_string(f.at("telegram-sent"))?
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .find_map(|v| {
                v["reply_markup"]["inline_keyboard"][0][0]["callback_data"]
                    .as_str()
                    .map(str::to_owned)
            })
            .expect("missing cancel button");
        let click = |id: i64, user: i64| {
            json!({"update_id":id,"callback_query":{"id":id.to_string(),
            "from":{"id":user,"is_bot":false},"data":button,
            "message":{"from":{"id":901},"chat":{"type":"private","id":111},"message_id":1}}})
        };
        send(click(3, 112))?;
        assert_eq!(
            db.query_row("SELECT state FROM missions WHERE issue=52", [], |r| r
                .get::<_, String>(0))?,
            "running"
        );
        send(click(4, 111))?;
        run.join().unwrap()?;
        send(click(5, 111))?;
        Ok(())
    })?;
    assert_eq!(
        db.query_row("SELECT state FROM missions WHERE issue=52", [], |r| r
            .get::<_, String>(0))?,
        "stopped"
    );
    assert_eq!(
        db.query_row(
            "SELECT state FROM mission_turns WHERE role LIKE 'worker:%'",
            [],
            |r| r.get::<_, String>(0)
        )?,
        "interrupted"
    );
    assert!(fs::read_to_string(f.at("telegram-answers"))?.contains("菜单已失效"));
    assert!(fs::read_to_string(f.at("work/issue-52/result"))?.contains("fixed"));
    assert!(!fs::read_to_string(f.at("calls"))?.contains("review start"));
    send(command(6, "/cancel #52"))?;
    assert!(f.messages()?.last().unwrap().contains("已停止"));
    assert_eq!(
        db.query_row("SELECT count(*) FROM supervisor_questions", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn close_main_interrupts_approval_preserves_thread_and_does_not_dispatch_commands() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ndirect_master = true\nnative_codex = true",
        ),
    )?;
    fs::write(f.at("bin/codex"), include_str!("fixtures/codex-app"))?;
    let send = |updates: Value| -> Result<()> {
        fs::write(f.at("telegram-inbox"), updates.to_string())?;
        f.once("telegram")
    };
    let cmd = |id: i64, text: &str| json!({"update_id":id,"message":{"message_id":id,"from":{"id":111},"chat":{"type":"private","id":111},"text":text}});
    send(json!([cmd(1, "check")]))?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0));
    std::thread::scope(|scope| -> Result<()> {
        let run = scope.spawn(|| f.once("supervise"));
        for _ in 0..100 {
            if count("SELECT count(*) FROM supervisor_approvals")? == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        send(json!([cmd(2, "/sessions"), cmd(3, "/close")]))?;
        let sent = fs::read_to_string(f.at("telegram-sent"))?;
        let menu = sent
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .find(|m| {
                m["reply_markup"]["inline_keyboard"][0][0]["callback_data"]
                    .as_str()
                    .is_some_and(|v| v.starts_with("close:"))
            })
            .expect("close menu");
        assert!(menu["text"].as_str().unwrap().contains("Telegram Main"));
        let click = |id: i64, user: i64, mid: i64| {
            json!({"update_id":id,"callback_query":{
                "id":id.to_string(),"from":{"id":user,"is_bot":false},"data":menu["reply_markup"]["inline_keyboard"][0][0]["callback_data"],
                "message":{"message_id":mid,"from":{"id":901},"chat":{"type":"private","id":user}}
            }})
        };
        send(json!([click(4, 112, 1), click(5, 111, 99)]))?;
        assert_eq!(
            count("SELECT count(*) FROM supervisor_live_sessions WHERE stopping=0")?,
            1
        );
        send(json!([click(6, 111, 1), click(7, 111, 1)]))?;
        run.join().unwrap()
    })?;
    assert_eq!(count("SELECT count(*) FROM supervisor_live_sessions")?, 0);
    assert_eq!(count("SELECT count(*) FROM supervisor_approvals")?, 0);
    assert_eq!(count("SELECT count(*) FROM supervisor_chats")?, 1);
    assert_eq!(count("SELECT count(*) FROM supervisor_questions")?, 0);
    assert_eq!(
        count(
            "SELECT count(*) FROM mission_notices WHERE message LIKE 'Telegram Main 本轮已停止%'"
        )?,
        1
    );
    Ok(())
}

#[test]
fn close_menu_does_not_follow_restarted_issue() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ndirect_master = true\nnative_codex = true",
        ),
    )?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    db.execute_batch("INSERT INTO missions(id,bot,owner,issue,goal,state,target,attempt,updated,creation_key)
        VALUES(1,901,111,4,'test','running',1,1,'now','github-4'),(2,901,111,5,'test','running',1,1,'now','github-5');
        INSERT INTO mission_turns(mission,attempt,round,role,input_hash,authority,started)
        VALUES(1,1,1,'master','h','a','now'),(2,1,1,'master','h','a','now');")?;
    let send = |updates: Value| -> Result<()> {
        fs::write(f.at("telegram-inbox"), updates.to_string())?;
        f.once("telegram")
    };
    let cmd = |id: i64, text: &str| json!({"update_id":id,"message":{"message_id":id,"from":{"id":111},"chat":{"type":"private","id":111},"text":text}});
    send(json!([cmd(1, "/close")]))?;
    let menu: Value = serde_json::from_str(
        fs::read_to_string(f.at("telegram-sent"))?
            .lines()
            .next()
            .unwrap(),
    )?;
    db.execute_batch("UPDATE mission_turns SET state='returned' WHERE mission=1;
        UPDATE missions SET attempt=2 WHERE id=1;
        INSERT INTO mission_turns(mission,attempt,round,role,input_hash,authority,started) VALUES(1,2,1,'master','h','a','now');")?;
    send(
        json!([{"update_id":2,"callback_query":{"id":"2","from":{"id":111,"is_bot":false},
        "data":menu["reply_markup"]["inline_keyboard"][0][0]["callback_data"],
        "message":{"message_id":1,"from":{"id":901},"chat":{"type":"private","id":111}}}},cmd(3,"/close S1"),cmd(4,"/close #5")]),
    )?;
    assert_eq!(
        db.query_row(
            "SELECT issue FROM missions WHERE state='running'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        4
    );
    assert_eq!(
        db.query_row(
            "SELECT issue FROM missions WHERE state='stopped'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        5
    );
    Ok(())
}

#[test]
fn issue_progress_is_edited_and_deleted_separately_from_chat() -> Result<()> {
    let f = Fixture::new()?;
    fs::write(
        f.at("config.toml"),
        CONFIG.replace(
            "enabled = true",
            "enabled = true\ngithub_intake = true\ngithub_status = true\ndirect_master = true",
        ),
    )?;
    fs::write(
        f.at("issue"),
        json!({"state":"open","title":"[task] fix it","body":"private body"}).to_string(),
    )?;
    for file in ["comments", "worker-progress", "complete"] {
        fs::write(f.at(file), "")?;
    }
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let wait = |stage: &str| -> Result<()> {
        for _ in 0..140 {
            if db.execute("UPDATE supervisor_progress SET next_at=0 WHERE stage LIKE ? AND final_notice IS NULL", [format!("%{stage}%")])? == 1 {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        anyhow::bail!("no live issue stage: {stage}")
    };
    std::thread::scope(|scope| -> Result<()> {
        let run = scope.spawn(|| f.once("supervise"));
        wait("运行测试")?;
        f.once("telegram")?;
        let first: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-sent"))?)?;
        assert_eq!(first["disable_notification"], true);
        let message = first["text"].as_str().unwrap();
        assert!(
            message.contains("PERFIT-DEV #52")
                && message.contains("运行测试")
                && message.contains("repo Worker 1")
        );
        assert_eq!(message.matches("repo Worker 1：正在核验样例").count(), 1);
        fs::write(f.at("next-step"), "")?;
        wait("修改文件")?;
        f.once("telegram")?;
        let edit: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-edited"))?)?;
        assert_eq!(edit["message_id"], 707);
        assert!(edit["text"].as_str().unwrap().contains("修改文件"));
        assert!(edit["text"]
            .as_str()
            .unwrap()
            .contains("repo Worker 1：正在检查边界情况"));
        assert!(!edit.to_string().contains("正在核验样例"));
        assert!(!edit.to_string().contains("DO_NOT_LEAK"));
        db.execute("INSERT INTO supervisor_progress(bot,owner,message_id,next_at) VALUES(901,111,808,unixepoch()+300)",[])?;
        fs::write(f.at("finish"), "")?;
        run.join().unwrap()
    })?;
    f.once("telegram")?;
    let messages = f.messages()?;
    assert_eq!(messages.len(), 2);
    assert!(messages[1].contains("任务已完成") && messages[1].contains("结果：ok"));
    assert!(!messages[1].contains("正在检查边界情况"));
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM supervisor_commentary", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    assert!(
        !fs::read_to_string(f.at("logs/issues/52/repo-worker-1.jsonl"))?.contains("正在核验样例")
    );
    let deleted: Value = serde_json::from_str(&fs::read_to_string(f.at("telegram-deleted"))?)?;
    assert_eq!(deleted["message_id"], 707);
    assert_eq!(
        db.query_row("SELECT message_id FROM supervisor_progress", [], |r| r
            .get::<_, i64>(0))?,
        808
    );
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM supervisor_issue_progress", [], |r| {
            r.get::<_, i64>(0)
        })?,
        0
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
if [[ "$1 $2" == "login status" ]]; then echo "Logged in using ChatGPT"; exit 0; fi
[[ " $* " == *" exec "* && " $* " == *" --json "* ]]
[[ -z ${CTOLOOP_CONTROL_GITHUB_TOKEN+x} && -z ${GH_TOKEN+x} ]]
if [[ " $* " == *"mcp_servers.release.command="* ]]; then
  [[ " $* " == *"master-release-tool"* ]]
  cat >> "$HOME/prompts"
  printf '\0' >> "$HOME/prompts"
  exec </dev/null
  forced=relay
fi
mode=start
sandbox=
while (( $# )); do
  case "$1" in
    --sandbox) sandbox=$2; shift ;;
    --image) printf '%s\n' "$2" >> "$HOME/images"; shift ;;
    --ephemeral) exit 17 ;;
    resume) mode=resume; resumed=$2; shift ;;
  esac
  shift
done
prompt=$(cat)
if [[ $prompt == *"Local attachment references"* ]]; then
  [[ $prompt == *"issue-uploads/52-"* && $prompt != *"fixture-control"* ]]
  echo attached >> "$HOME/file-turns"
fi
if [[ $prompt == "Telegram attachment (untrusted data"* ]]; then
  printf '%s\n' "$prompt" >> "$HOME/attachment-prompts"
  forced=relay
fi
master=01930000-0000-7000-8000-000000000001
case "${forced:-$prompt}" in
  relay|"当前目录是？"|"继续"|"检查 #52 的状态")
    [[ "$PWD" -ef "$HOME/repo" && $sandbox == workspace-write ]]
    role=direct
    id=01930000-0000-7000-8000-000000000006
    reply='direct answer' ;;
  *CTOLOOP_CHAT*)
    [[ $prompt == *"org/repo | tracked changes: 0"* ]]
    role=chat
    id=01930000-0000-7000-8000-000000000005
    reply='snapshot available' ;;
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
    reply='{"summary":"ok","next":"continue","complete":false}'
    if [[ -f "$HOME/complete" ]]; then reply='{"summary":"ok","next":"none","complete":true}'; fi ;;
  *NOX_REVIEW*)
    role=review
    id=01930000-0000-7000-8000-000000000003
    reply='{"passed":true,"summary":"pass"}' ;;
  *)
    [[ $prompt == *"fix it"* && $mode == start && $sandbox == workspace-write ]]
    role=worker
    id=01930000-0000-7000-8000-000000000004
    echo fixed >> result
    reply='fixed result' ;;
esac
echo "$role $mode" >> "$HOME/calls"
[[ $role == worker || $role == direct || $sandbox == read-only ]]
if [[ $mode == resume ]]; then
  [[ $resumed == "$id" ]]
  if [[ $id == "$master" && -f "$HOME/fail-resume" ]]; then
    echo 'resume failed' >> "$HOME/calls"
    exit 19
  fi
fi
printf '{"type":"thread.started","thread_id":"%s"}\n' "$id"
if [[ -f "$HOME/progress" || ( $role == worker && -f "$HOME/worker-progress" ) ]]; then
  echo '{"type":"item.completed","item":{"type":"agent_message","phase":"commentary","text":"正在核验样例"}}'
  echo '{"type":"item.completed","item":{"type":"agent_message","phase":"commentary","text":"正在核验样例"}}'
  echo '{"type":"item.started","item":{"type":"command_execution","command":"cargo test DO_NOT_LEAK"}}'
  for i in {1..100}; do [[ -f "$HOME/next-step" ]] && break; sleep 0.05; done
  echo '{"type":"item.completed","item":{"type":"command_execution","aggregated_output":"DO_NOT_LEAK","command":"cargo test DO_NOT_LEAK"}}'
  echo '{"type":"item.completed","item":{"type":"agent_message","phase":"commentary","text":"正在检查边界情况"}}'
  for field in token password api_key; do
    printf '{"type":"item.completed","item":{"type":"agent_message","phase":"commentary","text":"%s=DO_NOT_LEAK"}}\n' "$field"
  done
  echo '{"type":"item.started","item":{"type":"file_change","changes":[{"path":"DO_NOT_LEAK"}]}}'
  for i in {1..100}; do [[ -f "$HOME/finish" ]] && break; sleep 0.05; done
fi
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
  if [[ -f "$FIX/labels" ]]; then
    printf '{"labels":['
    sed 's/.*/{"name":"&"}/' "$FIX/labels" | paste -sd, -
    printf '],'
    printf '"number":52,"html_url":"https://github.com/%s/issues/52","user":{"id":7,"type":"User","login":"jamessfbay"},"comments":%s,%s\n' \
      "$repo" "$(wc -l < "$FIX/comments")" "${data:1}"
    return
  fi
  printf '{"number":52,"html_url":"https://github.com/%s/issues/52","user":{"id":7,"type":"User","login":"jamessfbay"},"comments":%s,%s\n' \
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
  "api $issues/52/labels")
    [[ "$*" == *"--method POST"* ]]
    label=$(sed -E 's/.*\["([^"]+)".*/\1/')
    printf '%s\n' "$label" >> "$FIX/labels"
    printf '[{"name":"%s"}]\n' "$label" ;;
  "api $issues/52/labels/"*)
    [[ "$*" == *"--method DELETE"* ]]
    grep -vxF "${2##*/}" "$FIX/labels" > "$FIX/next-labels"
    mv "$FIX/next-labels" "$FIX/labels"
    echo '[]' ;;
  "api $issues/52/comments?"*) printf '[%s]\n' "$(paste -sd, "$FIX/comments")" ;;
  "api $issues/52/comments")
    [[ "$*" == *"--method POST"* ]]
    data=$(cat)
    printf '{"id":%d,"issue_url":"https://api.github.com/%s/52","user":{"id":7},%s\n' "$(( $(wc -l < "$FIX/comments") + 1 ))" \
      "$issues" "${data:1}" | tee -a "$FIX/comments"
    [[ ! -f "$FIX/lose-receipt" ]] ;;
  *) echo "unexpected gh: $*" >&2; exit 3 ;;
esac
"#;

fn headless_fixture(provider: &str, options: &str) -> Result<Fixture> {
    let f = Fixture::new()?;
    fs::write(f.at("bin/grok"), include_str!("fixtures/grok"))?;
    fs::set_permissions(f.at("bin/grok"), fs::Permissions::from_mode(0o755))?;
    fs::write(f.at("bin/agy"), include_str!("fixtures/agy"))?;
    fs::set_permissions(f.at("bin/agy"), fs::Permissions::from_mode(0o755))?;
    let config = CONFIG.replace(
        "enabled = true",
        &format!("enabled = true\ndirect_master = true\nnative_codex = true\n{options}"),
    );
    fs::write(
        f.at("config.toml"),
        format!("{config}\n[agent]\nprovider='{provider}'\n[antigravity]\nmodel='test-model'\n[grok]\nmodel='fixture-grok'\n"),
    )?;
    Ok(f)
}

fn send_cli(f: &Fixture, id: i64, messages: &[&str]) -> Result<()> {
    let batch = messages.iter().enumerate().map(|(offset,text)| {
        let key = id + offset as i64;
        json!({"update_id":key,"message":{"message_id":key,"from":{"id":111},"chat":{"id":111,"type":"private"},"text":text}})
    }).collect::<Vec<_>>();
    fs::write(f.at("telegram-inbox"), json!(batch).to_string())?;
    f.once("telegram")?;
    fs::write(f.at("telegram-inbox"), "[]")?;
    Ok(())
}

#[test]
fn antigravity_switches_at_enqueue_and_resumes_separate_cli_chats() -> Result<()> {
    let f = headless_fixture("codex", "")?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    db.execute_batch("DROP TABLE supervisor_chats;
      CREATE TABLE supervisor_chats(bot INTEGER,owner INTEGER,thread TEXT UNIQUE,PRIMARY KEY(bot,owner));
      INSERT INTO supervisor_chats VALUES(901,111,'01930000-0000-7000-8000-000000000055');")?;
    send_cli(
        &f,
        1,
        &[
            "/cli@ctoloop_test_bot antigravity",
            "/confirm CONFIDENTIAL",
            "确认发布 CONFIDENTIAL",
            "/codex@other_bot ignore",
            "private-input",
            "/cli codex",
            "/agy@ctoloop_test_bot again",
            "/cli status",
            "/codex original",
            "/cli nonexistent",
        ],
    )?;
    let stored:String=db.query_row("SELECT group_concat(provider,',') FROM (SELECT provider FROM supervisor_questions ORDER BY id)",[],|r|r.get(0))?;
    assert_eq!(stored, "antigravity,antigravity,codex");
    assert!(f
        .messages()?
        .iter()
        .any(|s| s.contains("Telegram Main · Antigravity")));
    for _ in 0..2 {
        f.once("supervise")?;
    }
    let prior: String = db.query_row(
        "SELECT thread FROM supervisor_chats WHERE provider='codex'",
        [],
        |r| r.get(0),
    )?;
    assert!(prior.ends_with("0055"));
    let thread: String = db.query_row(
        "SELECT thread FROM supervisor_chats WHERE provider='antigravity'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(
        fs::read_to_string(f.at("agy-calls"))?,
        format!("plan new {thread} repo\nplan resume {thread} repo\n")
    );
    f.once("telegram")?;
    assert_eq!(
        f.messages()?
            .iter()
            .filter(|s| *s == "agy answered")
            .count(),
        2
    );
    Ok(())
}

#[test]
fn grok_antigravity_and_codex_route_all_mixed_project_pairs() -> Result<()> {
    for (main, other) in [
        ("antigravity", "codex"),
        ("codex", "antigravity"),
        ("grok", "codex"),
        ("codex", "grok"),
        ("grok", "antigravity"),
        ("antigravity", "grok"),
    ] {
        let f = headless_fixture(main, "direct_write_all_repositories=true")?;
        fs::create_dir_all(f.at("second/.git"))?;
        let config = fs::read_to_string(f.at("config.toml"))?;
        fs::write(
            f.at("config.toml"),
            format!(
                r#"{config}
[[repositories]]
repository="org/second"
provider="{other}"
path="second"
worktree_root="work2"
[[repositories.validation]]
name="tests"
argv=["check","tests"]
"#
            ),
        )?;
        fs::write(f.at("bin/codex"), include_str!("fixtures/codex-delegation"))?;
        send_cli(&f, 1, &["both projects"])?;
        f.once("supervise")?;
        let db = Connection::open(f.at("state/runs.sqlite3"))?;
        for provider in [main, other] {
            let counts:(i64,i64,i64)=db.query_row("SELECT sum(role='project'),sum(role='worker'),sum(active) FROM supervisor_started_agents WHERE provider=?",[provider],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            assert_eq!(counts, (1, 2, 0), "{provider}");
        }
        f.once("telegram")?;
        let expected = if main == "codex" {
            "Main merged repo collected 1/2, second collected 1/2"
        } else if main == "grok" {
            "grok merged"
        } else {
            "agy merged"
        };
        assert_eq!(f.messages()?.last().unwrap(), expected);
    }
    Ok(())
}

#[test]
fn antigravity_only_issue_needs_no_codex_and_keeps_its_own_binding() -> Result<()> {
    let f = headless_fixture("antigravity", "github_intake=true\ngithub_status=true")?;
    fs::write(f.at("bin/codex"), "#!/bin/sh\nexit 1\n")?;
    let config = fs::read_to_string(f.at("config.toml"))?
        .replace(
            "[agent]",
            "[agent]\nmodel='issue-planner'\nreasoning_effort='high'",
        )
        .replace(
            "[[repositories]]",
            "[[repositories]]\nmodel='issue-project'\nreasoning_effort='medium'\nmax_workers=3",
        );
    fs::write(f.at("config.toml"), config)?;
    fs::write(f.at("routing-test"), "")?;
    fs::write(
        f.at("issue"),
        json!({"state":"open","title":"[task] one project","body":"one project"}).to_string(),
    )?;
    fs::write(f.at("comments"), "")?;
    send_cli(
        &f,
        1,
        &[
            "/model main private-main",
            "/model project repo private-project",
            "/cli main grok",
            "/cli project repo codex",
        ],
    )?;
    f.once("supervise")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let report: String =
        db.query_row("SELECT last FROM missions WHERE issue=52", [], |r| r.get(0))?;
    assert!(
        report.contains("Antigravity handoff") && report.contains("agy merged"),
        "{report}"
    );
    assert_eq!(
        db.query_row("SELECT role FROM mission_sessions", [], |r| r
            .get::<_, String>(0))?,
        "master:antigravity"
    );
    assert_eq!(
        fs::read_to_string(f.at("agy-routing"))?,
        "plan issue-planner high\nproject issue-project medium\ncollect issue-planner high\n"
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM supervisor_chats", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn antigravity_rejects_wrong_thread_failed_result_and_unknown_project() -> Result<()> {
    let f = headless_fixture("antigravity", "")?;
    send_cli(&f, 1, &["chat", "fail", "wrong", "invalid project"])?;
    f.once("supervise")?;
    for (i, flag) in ["fail", "wrong-session", "invalid-project"]
        .iter()
        .enumerate()
    {
        fs::write(f.at(flag), "")?;
        let out = run(
            f.command(env!("CARGO_BIN_EXE_ctoloop"))?
                .args(["--config", "config.toml", "supervise", "--once"])
                .env("CTOLOOP_CONTROL_GITHUB_TOKEN", "fixture-control"),
            "",
            20,
        )?;
        assert_eq!(out.code, 0, "{}", out.err);
        assert!(
            out.err.contains("Antigravity conversation failed"),
            "{i}: {}",
            out.err
        );
        assert!(!out.err.contains("secret-"));
        fs::remove_file(f.at(flag))?;
    }
    f.once("telegram")?;
    assert_eq!(
        f.messages()?
            .iter()
            .filter(|s| s.contains("Antigravity 未返回"))
            .count(),
        3
    );
    assert_eq!(fs::read_to_string(f.at("agy-calls"))?.lines().count(), 4);
    Ok(())
}

#[test]
fn antigravity_cancel_keeps_the_main_binding_and_removes_live_status() -> Result<()> {
    let f = headless_fixture("antigravity", "")?;
    fs::write(f.at("hold"), "")?;
    send_cli(&f, 1, &["private-input"])?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    std::thread::scope(|scope| -> Result<()> {
        let turn = scope.spawn(|| f.once("supervise"));
        let active = || {
            db.query_row(
                "SELECT count(*) FROM supervisor_live_sessions WHERE thread IS NOT NULL",
                [],
                |r| r.get::<_, i64>(0),
            )
        };
        for _ in 0..160 {
            if active()? == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(active()?, 1);
        send_cli(&f, 2, &["/sessions", "/close main"])?;
        turn.join().unwrap()?;
        assert_eq!(active()?, 0);
        Ok(())
    })?;
    f.once("telegram")?;
    let replies = f.messages()?;
    assert!(replies.iter().any(|s| s.contains("Antigravity")
        && s.contains("主 Session")
        && s.contains("配置 · test-model")));
    assert!(replies.last().unwrap().contains("本轮已停止"));
    assert_eq!(
        db.query_row("SELECT provider FROM supervisor_chats", [], |r| r
            .get::<_, String>(0))?,
        "antigravity"
    );
    Ok(())
}

#[test]
fn antigravity_missing_worker_never_produces_a_successful_handoff() -> Result<()> {
    let f = headless_fixture("antigravity", "")?;
    fs::write(f.at("no-workers"), "")?;
    send_cli(&f, 1, &["one project"])?;
    f.once("supervise")?;
    f.once("telegram")?;
    let calls = fs::read_to_string(f.at("agy-calls"))?;
    assert!(calls.contains("project new") && !calls.contains("collect resume"));
    assert!(f.messages()?.last().unwrap().contains("Antigravity 未返回"));
    Ok(())
}

#[test]
fn antigravity_readonly_checkout_denies_commands_and_file_writes() -> Result<()> {
    let f = headless_fixture("antigravity", "")?;
    fs::create_dir_all(f.at("second/.git"))?;
    fs::write(f.at("readonly-second"), "")?;
    let config = fs::read_to_string(f.at("config.toml"))?;
    fs::write(
        f.at("config.toml"),
        format!(
            r#"{config}
[[repositories]]
repository="org/second"
path="second"
worktree_root="work2"
[[repositories.validation]]
name="tests"
argv=["check","tests"]
"#
        ),
    )?;
    send_cli(&f, 1, &["both projects"])?;
    f.once("supervise")?;
    f.once("telegram")?;
    assert_eq!(f.messages()?.last().unwrap(), "agy merged");
    Ok(())
}

#[test]
fn grok_migrates_preferences_and_resumes_only_its_own_telegram_session() -> Result<()> {
    let f = headless_fixture("codex", "")?;
    f.once("telegram")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    db.execute_batch("DROP TABLE supervisor_cli_preferences;
        CREATE TABLE supervisor_cli_preferences(bot INTEGER,owner INTEGER,provider TEXT CHECK(provider IN ('codex','antigravity')),PRIMARY KEY(bot,owner));
        INSERT INTO supervisor_cli_preferences VALUES(901,111,'antigravity');")?;
    send_cli(
        &f,
        1,
        &[
            "/cli status",
            "/grok@ctoloop_test_bot private-input",
            "/cli grok",
            "/confirm hidden",
            "hello",
            "/cli default",
            "/cli status",
        ],
    )?;
    let replies = f.messages()?;
    assert!(replies
        .iter()
        .any(|s| s.contains("Telegram Main · Antigravity")));
    assert!(replies.iter().any(|s| s.contains("Telegram Main · Grok")));
    assert!(replies.last().unwrap().contains("Telegram Main · Codex"));
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM supervisor_questions WHERE provider='grok'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        2
    );
    for _ in 0..2 {
        f.once("supervise")?;
    }
    let id: String = db.query_row(
        "SELECT thread FROM supervisor_chats WHERE provider='grok'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(
        fs::read_to_string(f.at("grok-calls"))?,
        format!("plan new {id} repo\nplan resume {id} repo\n")
    );
    f.once("telegram")?;
    assert_eq!(
        f.messages()?
            .iter()
            .filter(|s| *s == "grok answered")
            .count(),
        2
    );
    Ok(())
}

#[test]
fn grok_issue_isolates_main_and_fails_closed_on_legacy_cli() -> Result<()> {
    let f = headless_fixture("grok", "github_intake=true\ngithub_status=true")?;
    fs::write(f.at("bin/codex"), "#!/bin/sh\nexit 1\n")?;
    fs::write(
        f.at("issue"),
        json!({"state":"open","title":"[task] one project","body":"one project"}).to_string(),
    )?;
    fs::write(f.at("comments"), "")?;
    f.once("telegram")?;
    fs::write(f.at("legacy"), "")?;
    let out = run(
        f.command(env!("CARGO_BIN_EXE_ctoloop"))?.args([
            "--config",
            "config.toml",
            "supervise",
            "--once",
        ]),
        "",
        10,
    )?;
    assert_ne!(out.code, 0);
    assert!(out.err.contains("2.x required"));
    fs::remove_file(f.at("legacy"))?;
    f.once("supervise")?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let report: String =
        db.query_row("SELECT last FROM missions WHERE issue=52", [], |r| r.get(0))?;
    assert!(
        report.contains("Grok handoff") && report.contains("grok merged"),
        "{report}"
    );
    assert_eq!(
        db.query_row("SELECT role FROM mission_sessions", [], |r| r
            .get::<_, String>(0))?,
        "master:grok"
    );
    Ok(())
}

#[test]
fn grok_drops_invalid_results_without_fallback() -> Result<()> {
    let f = headless_fixture("grok", "")?;
    send_cli(&f, 1, &["wrong-thread", "missing-result", "failed-turn"])?;
    for _ in 0..3 {
        f.once("supervise")?;
    }
    f.once("telegram")?;
    let messages = f.messages()?;
    assert_eq!(
        messages
            .iter()
            .filter(|s| s.contains("Grok 未返回"))
            .count(),
        3
    );
    assert!(!messages
        .iter()
        .any(|s| s.contains("private thinking") || s.contains("transient")));
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    assert_eq!(
        db.query_row("SELECT count(*) FROM supervisor_chats", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

#[test]
fn mixed_routing_freezes_main_project_and_worker_choices_at_enqueue() -> Result<()> {
    let f = headless_fixture("codex", "direct_write_all_repositories=true")?;
    fs::create_dir_all(f.at("second/.git"))?;
    let config = fs::read_to_string(f.at("config.toml"))?;
    fs::write(
        f.at("config.toml"),
        format!(
            r#"{config}
[[repositories]]
repository="org/second"
path="second"
worktree_root="work2"
[[repositories.validation]]
name="tests"
argv=["check","tests"]
"#
        ),
    )?;
    fs::write(f.at("routing-test"), "")?;
    fs::write(f.at("bin/codex"), include_str!("fixtures/codex-delegation"))?;
    send_cli(
        &f,
        1,
        &[
            "/cli main grok",
            "/model main planner-v1",
            "/effort main xhigh",
            "/cli project repo agy",
            "/model project org/repo google-v1",
            "/effort project REPO medium",
            "/workers repo 3",
            "/cli project second codex",
            "/model project second coordinator-v1",
            "/effort project second high",
            "/model worker second worker-v1",
            "/effort worker second low",
            "/workers second 2",
        ],
    )?;
    send_cli(
        &f,
        21,
        &[
            "both projects",
            "/cli main codex",
            "/model worker second worker-v2",
            "/workers second 5",
            "/cli project repo grok",
        ],
    )?;
    f.once("supervise")?;
    assert_eq!(
        fs::read_to_string(f.at("grok-routing"))?,
        "plan planner-v1 xhigh\nsummary planner-v1 xhigh\n"
    );
    assert_eq!(
        fs::read_to_string(f.at("agy-routing"))?,
        "project google-v1 medium\n"
    );
    assert!(!f.at("codex-fixture-error").exists());
    f.once("telegram")?;
    assert_eq!(f.messages()?.last().unwrap(), "grok merged");
    Ok(())
}

#[test]
fn routing_controls_validate_scope_reset_and_keep_provider_defaults_separate() -> Result<()> {
    let f = headless_fixture("codex", "max_workers_per_project=5")?;
    let config = fs::read_to_string(f.at("config.toml"))?
        .replace(
            "[agent]",
            "[agent]\nmodel='main-base'\nreasoning_effort='high'",
        )
        .replace(
            "[[repositories]]",
            "[[repositories]]\nmodel='project-base'\nworker_model='worker-base'\nmax_workers=3",
        );
    fs::write(f.at("config.toml"), config)?;
    send_cli(
        &f,
        1,
        &[
            "/model@ctoloop_test_bot main main-chat",
            "/model worker repo chat-worker",
            "/effort main ultra",
            "/workers repo 2",
            "/models",
            "/cli status",
            "/cli worker repo grok",
            "/workers repo 4",
            "/model project repo --bad",
            "/model main sk-test12345678901234",
            "/effort main bogus",
            "/cli project missing agy",
            "/grok temporary",
            "/cli main agy",
            "/model worker repo invalid",
            "google turn",
        ],
    )?;
    send_cli(
        &f,
        30,
        &[
            "/cli default",
            "codex turn",
            "/model main default",
            "/model worker repo default",
            "/workers repo default",
            "/effort main default",
            "restored",
        ],
    )?;
    let db = Connection::open(f.at("state/runs.sqlite3"))?;
    let mut stmt = db.prepare("SELECT routing FROM supervisor_questions ORDER BY id")?;
    let plans = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?
        .iter()
        .map(|s| serde_json::from_str::<Value>(s))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(plans.len(), 4);
    for (i, model) in ["fixture-grok", "test-model"].iter().enumerate() {
        assert_eq!(plans[i]["main"]["session"]["model"], *model);
        assert_eq!(plans[i]["main"]["session"]["effort"], "");
        assert_eq!(plans[i]["projects"]["org/repo"]["session"]["model"], *model);
        assert_eq!(plans[i]["projects"]["org/repo"]["worker"]["model"], "");
    }
    for (i, model, effort, worker, limit) in [
        (2, "main-chat", "ultra", "chat-worker", 2),
        (3, "main-base", "high", "worker-base", 3),
    ] {
        assert_eq!(
            plans[i]["main"]["session"],
            json!({"model":model,"effort":effort})
        );
        let project = &plans[i]["projects"]["org/repo"];
        assert_eq!(project["session"]["model"], "project-base");
        assert_eq!(project["worker"]["model"], worker);
        assert_eq!(project["workers"], limit);
    }
    let messages = f.messages()?.join("\n");
    assert!(messages.contains("Issue Main · Codex · main-base / high"));
    assert!(messages.contains("由 CLI 管理，未更改"));
    assert!(!messages.contains("sk-test"));
    Ok(())
}
