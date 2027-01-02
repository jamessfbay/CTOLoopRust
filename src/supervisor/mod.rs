//! Private issue missions use a separate queue from the existing PR delivery service.
mod authority;
mod chat;
mod codex;
mod control;
mod delegation;
mod intent;
mod journal;
mod login;
mod messages;
mod native;
pub(crate) mod permission;
mod progress;
mod publish;
mod round;
pub(crate) mod routing;
mod workspace;
mod writes;

use crate::{
    config::{Config, Provider},
    db::now,
    process::clip,
    service::{Service, STOP},
};
use anyhow::{ensure, Context, Result};
use messages::notice;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs::OpenOptions, sync::atomic::Ordering, time::Duration};

pub(crate) use chat::enqueue;
pub(crate) use control::status::stop_issue;
pub use delegation::serve as serve_delegation_tool;
pub use messages::ingest;
pub(crate) use messages::{claim_input, ingest_attachment, private_sender};
pub use publish::serve_tool;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    pub direct_master: bool,
    pub native_codex: bool,
    pub max_concurrent_issues: usize,
    pub direct_write_all_repositories: bool,
    pub publish: publish::Settings,
    pub github_intake: bool,
    pub github_status: bool,
    pub github_auto_from: Option<i64>,
    pub github_attachments: bool,
    pub max_projects: usize,
    pub max_workers_per_project: usize,
    pub round_timeout_seconds: u64,
    pub master_bindings: BTreeMap<String, String>,
    pub authority_command: Vec<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            direct_master: false,
            native_codex: false,
            max_concurrent_issues: 5,
            direct_write_all_repositories: false,
            publish: Default::default(),
            github_intake: false,
            github_status: false,
            github_auto_from: None,
            github_attachments: false,
            max_projects: 3,
            max_workers_per_project: 6,
            round_timeout_seconds: 7200,
            master_bindings: BTreeMap::new(),
            authority_command: vec![],
        }
    }
}
impl Settings {
    fn issue_notifications(&self) -> bool {
        self.direct_master && self.github_status
    }

    pub fn validate(&self, cfg: &Config) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        ensure!(
            cfg.telegram
                .as_ref()
                .is_some_and(|t| !t.allowed_user_ids.is_empty() && t.allow_issue_writes),
            "supervisor requires Telegram private user IDs and allow_issue_writes"
        );
        ensure!(
            !self.native_codex
                || (self.direct_master && (!self.github_intake || self.github_status)),
            "native_codex requires direct_master and status sync for GitHub intake"
        );
        ensure!(
            !self.direct_write_all_repositories || self.direct_master,
            "direct_write_all_repositories requires direct_master"
        );
        ensure!(
            !self.direct_master
                || cfg
                    .telegram
                    .as_ref()
                    .is_some_and(|t| t.allowed_user_ids.len() == 1),
            "direct_master requires exactly one trusted Telegram owner"
        );
        ensure!(
            self.github_auto_from.is_none_or(|n| n > 0 && self.github_status)
                && (!self.github_attachments || self.github_intake),
            "github_auto_from requires a positive issue number and github_status; attachments require github_intake"
        );
        ensure!(
            !self.github_status || self.github_intake,
            "github_status requires github_intake"
        );
        ensure!(
            !self.github_intake
                || cfg
                    .telegram
                    .as_ref()
                    .is_some_and(|t| t.allowed_user_ids.len() == 1),
            "GitHub intake requires exactly one trusted Telegram owner"
        );
        ensure!(
            (1..=8).contains(&self.max_projects)
                && (1..=32).contains(&self.max_concurrent_issues)
                && (1..=6).contains(&self.max_workers_per_project)
                && (10..=86400).contains(&self.round_timeout_seconds),
            "invalid supervisor bounds"
        );
        ensure!(
            !cfg.repositories.is_empty()
                && cfg.repositories.iter().all(|r| !r.validation.is_empty()),
            "supervised projects require validation commands"
        );
        ensure!(
            self.native_codex || !(uses(cfg, Provider::Antigravity) || uses(cfg, Provider::Grok)),
            "Antigravity and Grok require supervisor.native_codex and direct_master"
        );
        ensure!(
            cfg.agent.provider == Provider::Codex || self.master_bindings.is_empty(),
            "master_bindings are Codex-only"
        );
        routing::validate(cfg)?;
        self.publish.validate(cfg)?;
        let mut unique = std::collections::HashSet::new();
        for (number, id) in &self.master_bindings {
            ensure!(
                number
                    .parse::<i64>()
                    .is_ok_and(|n| n > 0 && n.to_string() == *number)
                    && id.len() == 36
                    && id
                        .bytes()
                        .enumerate()
                        .all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) {
                            c == b'-'
                        } else {
                            c.is_ascii_hexdigit()
                        })
                    && unique.insert(id.to_ascii_lowercase()),
                "invalid or repeated master binding"
            );
        }
        if let Some(bin) = self.authority_command.first() {
            ensure!(
                std::path::Path::new(bin).is_absolute(),
                "authority command must be absolute"
            )
        }
        Ok(())
    }
}

fn authorized(s: &Service, owner: i64) -> bool {
    s.cfg
        .telegram
        .as_ref()
        .is_some_and(|t| t.allowed_user_ids.contains(&owner) && t.allow_issue_writes)
}

pub fn init(s: &Service) -> Result<()> {
    ensure!(s.cfg.supervisor.enabled, "enable [supervisor] first");
    let mut db = s.db.conn()?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Older preference tables only allowed Codex and Antigravity.
    let upgrade_preferences:bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='supervisor_cli_preferences' AND instr(sql,?1)=0)",
        ["'grok'"], |row|row.get(0))?;
    if upgrade_preferences {
        tx.execute_batch("ALTER TABLE supervisor_cli_preferences RENAME TO old_cli_preferences;")?;
    }
    tx.execute_batch(include_str!("schema.sql"))?;
    if upgrade_preferences {
        tx.execute_batch(
            "INSERT INTO supervisor_cli_preferences(bot,owner,provider)
            SELECT bot,owner,provider FROM old_cli_preferences;
            DROP TABLE old_cli_preferences;",
        )?;
    }
    let has_roles: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('supervisor_started_agents') WHERE name='role')",
        [],
        |r| r.get(0),
    )?;
    if !has_roles {
        tx.execute_batch(
            "ALTER TABLE supervisor_started_agents
                ADD COLUMN role TEXT NOT NULL DEFAULT 'unknown' CHECK(role IN ('unknown','advisor','project','worker'));
             ALTER TABLE supervisor_started_agents ADD COLUMN repository TEXT;",
        )?;
    }
    if !tx.column_exists(None, "supervisor_started_agents", "active")? {
        tx.execute_batch(
            "ALTER TABLE supervisor_started_agents ADD COLUMN active INTEGER NOT NULL DEFAULT 0;",
        )?;
    }
    if !tx.column_exists(None, "supervisor_chats", "provider")? {
        tx.execute_batch("ALTER TABLE supervisor_chats RENAME TO old_supervisor_chats;
            CREATE TABLE supervisor_chats (
                bot INTEGER NOT NULL,owner INTEGER NOT NULL,
                provider TEXT NOT NULL DEFAULT 'codex',thread TEXT NOT NULL COLLATE NOCASE,
                UNIQUE(provider,thread),PRIMARY KEY(bot,owner,provider));
            INSERT INTO supervisor_chats(bot,owner,thread) SELECT bot,owner,thread FROM old_supervisor_chats;
            DROP TABLE old_supervisor_chats;")?;
    }
    for table in [
        "supervisor_questions",
        "supervisor_progress",
        "supervisor_started_agents",
    ] {
        if !tx.column_exists(None, table, "provider")? {
            tx.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN provider TEXT NOT NULL DEFAULT 'codex';"
            ))?;
        }
    }
    for table in ["supervisor_questions", "supervisor_progress"] {
        if !tx.column_exists(None, table, "routing")? {
            tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN routing TEXT;"))?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn uses(cfg: &Config, provider: Provider) -> bool {
    cfg.agent.provider == provider
        || cfg
            .repositories
            .iter()
            .any(|r| r.provider == Some(provider))
}

pub fn check(s: &Service) -> Result<()> {
    init(s)?;
    if uses(&s.cfg, Provider::Grok) {
        native::check_grok(&s.cfg)?;
    }
    if uses(&s.cfg, Provider::Antigravity) {
        native::check_antigravity(&s.cfg)?;
    }
    for repo in &s.cfg.repositories {
        ensure!(
            std::path::Path::new(&repo.path).join(".git").exists(),
            "checkout missing for {}",
            repo.repository
        );
    }
    if uses(&s.cfg, Provider::Codex) {
        login::ensure_login(&s.cfg, true)?;
        let mut cmd = crate::process::clean(
            &s.cfg.codex.executable,
            std::path::Path::new(&s.cfg.repositories[0].path),
            &s.cfg.repositories[0],
        );
        let native = s.cfg.supervisor.native_codex;
        let help = crate::process::run(
            cmd.args([if native { "app-server" } else { "exec" }, "--help"]),
            "",
            10,
        )?
        .checked()?;
        if !native && !s.cfg.codex.reasoning_effort.is_empty() {
            ensure!(
                help.contains("--effort"),
                "configured Codex CLI lacks --effort"
            );
        }
        let flags: &[&str] = if native {
            &["--stdio"]
        } else {
            &["--ignore-user-config", "--ignore-rules", "--json", "resume"]
        };
        for &flag in flags {
            ensure!(help.contains(flag), "configured Codex CLI lacks {flag}");
        }
    }
    if s.cfg.supervisor.github_intake {
        println!(
            "Eligible private GitHub submissions: {}",
            control::submissions(&s.cfg)?.len()
        );
    } else {
        control::check(&s.cfg)?;
    }
    println!(
        "Private {} and configured CLI capabilities checked; {} configured projects. No task started.",
        control::REPOSITORY,
        s.cfg.repositories.len()
    );
    Ok(())
}

fn intake(s: &Service) -> Result<Vec<i64>> {
    let mut db = s.db.conn()?;
    let Some(bot) = db
        .query_row(
            "SELECT bot FROM supervisor_gateway WHERE singleton=1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    else {
        anyhow::bail!("waiting for Telegram getMe before accepting private issues");
    };
    let owner = s
        .cfg
        .telegram
        .as_ref()
        .context("missing operator")?
        .allowed_user_ids[0];
    let inbox = control::inbox(&s.cfg)?;
    let submissions = inbox.submissions()?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for (issue, goal) in submissions {
        if tx.execute(
            "INSERT INTO missions(bot,owner,issue,goal,state,target,updated,creation_key)
          VALUES(?,?,?,?,'queued',1,?,?) ON CONFLICT(issue) DO NOTHING",
            params![bot, owner, issue, goal, now(), format!("github-{issue}")],
        )? == 1
        {
            if s.cfg.supervisor.issue_notifications() {
                inbox.notify_new(&tx, bot, owner, issue)?;
            } else {
                notice(
                    s,
                    &tx,
                    tx.last_insert_rowid(),
                    &format!("已接收 GitHub 工作 PERFIT-DEV #{issue}，等待本地执行。"),
                )?;
            }
        }
    }
    tx.commit()?;
    if s.cfg.supervisor.github_status {
        let ready = inbox.reconcile(s, bot, owner)?;
        if s.cfg.supervisor.issue_notifications() {
            inbox.notify_changes(&mut db, bot, owner)?;
        }
        return Ok(ready);
    }
    Ok(Vec::new())
}

struct Mission {
    id: i64,
    issue: Option<i64>,
    goal: String,
    key: String,
    revision: i64,
    round: i64,
    target: i64,
    attempt: i64,
    last: String,
}

fn claim(s: &Service, eligible: Option<&[i64]>) -> Result<Option<Mission>> {
    let mut db = s.db.conn()?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row = tx
        .query_row(
            "SELECT id,issue,goal,creation_key,revision,round,target,attempt,last,owner
        FROM missions WHERE state='queued'
          AND (?1 IS NULL OR id IN (SELECT value FROM json_each(?1)))
        ORDER BY updated,id LIMIT 1",
            [eligible.map(serde_json::to_string).transpose()?],
            |r| {
                Ok((
                    Mission {
                        id: r.get(0)?,
                        issue: r.get(1)?,
                        goal: r.get(2)?,
                        key: r.get(3)?,
                        revision: r.get(4)?,
                        round: r.get::<_, i64>(5)? + 1,
                        target: r.get(6)?,
                        attempt: r.get::<_, i64>(7)? + 1,
                        last: r.get(8)?,
                    },
                    r.get::<_, i64>(9)?,
                ))
            },
        )
        .optional()?;
    let Some((job, owner)) = row else {
        return Ok(None);
    };
    let allowed = authorized(s, owner);
    tx.execute(
        "UPDATE missions SET state=?,attempt=?,updated=? WHERE id=?",
        params![
            if allowed { "running" } else { "blocked" },
            job.attempt,
            now(),
            job.id
        ],
    )?;
    tx.commit()?;
    Ok(allowed.then_some(job))
}

impl Mission {
    fn live(&self, s: &Service) -> bool {
        !STOP.load(Ordering::Relaxed) && s.db.conn().and_then(|db| Ok(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM missions WHERE id=? AND state='running' AND revision=? AND attempt=?)",
            params![self.id,self.revision,self.attempt],|r|r.get::<_,bool>(0))?)).unwrap_or(false)
    }

    fn execute(&self, s: &Service, interval: Option<Duration>) -> Result<()> {
        let db = s.db.conn()?;
        ensure!(self.live(s), "interrupted");
        let issue = match self.issue {
            Some(n) => n,
            None => {
                ensure!(
                    self.key.starts_with(messages::ISSUE_REQUEST),
                    "没有明确的建单请求，未创建 Issue。请重新发送「/issue 具体目标」"
                );
                let n = control::create(&s.cfg, &self.key, &self.goal)
                    .context("create private issue")?;
                db.execute(
                    "UPDATE missions SET issue=? WHERE id=?",
                    params![n, self.id],
                )?;
                n
            }
        };
        // In native daemon mode a single poller owns all GitHub state
        // transitions. Workers must not independently replay commands.
        let Some(interval) = interval.filter(|_| s.cfg.supervisor.github_status) else {
            return self.execute_issue(s, issue);
        };
        control::status::sync(s, issue, self.id)?;
        // Poll only this issue during a long round. The existing cancellation
        // token observes changes to the mission revision in SQLite.
        std::thread::scope(|scope| {
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            scope.spawn(move || {
                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                    rx.recv_timeout(interval)
                {
                    if !self.live(s) {
                        break;
                    }
                    let poll = if s.cfg.supervisor.issue_notifications() {
                        intake(s).map(|_| ())
                    } else {
                        control::status::sync(s, issue, self.id)
                    };
                    if let Err(e) = poll {
                        eprintln!("PERFIT-DEV #{issue} status poll: {e}");
                    }
                }
            });
            let result = self.execute_issue(s, issue);
            drop(tx);
            result
        })
    }

    fn execute_issue(&self, s: &Service, issue: i64) -> Result<()> {
        let db = s.db.conn()?;
        ensure!(self.live(s), "interrupted");
        // A failed remote receipt retries the same marker, never the completed work.
        let pending: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM mission_rounds WHERE mission=? AND published=0)",
            [self.id],
            |r| r.get(0),
        )?;
        if !pending {
            if self.key.starts_with("github-") {
                ensure!(s.cfg.supervisor.github_intake, "GitHub intake disabled");
                control::verify_submission(&s.cfg, issue, &self.goal)
                    .context("GitHub assignment changed or withdrawn")?;
            }
            let mut q = db.prepare(
                "SELECT id,text FROM mission_guidance WHERE mission=? AND published=0 ORDER BY id",
            )?;
            let inputs = q
                .query_map([self.id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (id, text) in inputs {
                ensure!(self.live(s), "interrupted");
                control::comment(
                    &s.cfg,
                    issue,
                    &format!("{}-guidance-{id}", self.key),
                    &format!("Operator guidance:\n{text}"),
                )
                .context("publish operator guidance")?;
                db.execute("UPDATE mission_guidance SET published=1 WHERE id=?", [id])?;
            }
            let context = control::context(&s.cfg, issue).context("read private issue")?;
            let guidance:String=db.query_row("SELECT COALESCE(group_concat(text, char(10)), '') FROM
                (SELECT text FROM (SELECT id,text FROM mission_guidance WHERE mission=? ORDER BY id DESC LIMIT 4) ORDER BY id)",[self.id],|r|r.get(0))?;
            notice(
                s,
                &db,
                self.id,
                &format!(
                    "PERFIT-DEV #{issue} · 第 {}/{} 轮开始 · Issue Master",
                    self.round, self.target
                ),
            )?;
            let result = round::execute(s, self, issue, &context, &guidance);
            ensure!(self.live(s), "interrupted");
            let (report, success, complete) = match result {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("supervisor #{issue}: {e:#}");
                    (
                        format!(
                            "Round {} blocked: {}. Local inspection required. No release.",
                            self.round,
                            clip(&e.to_string(), 240)
                        ),
                        false,
                        false,
                    )
                }
            };
            db.execute(
                "INSERT INTO mission_rounds(mission,attempt,round,report,success,complete)
                VALUES(?,?,?,?,?,?)",
                params![self.id, self.attempt, self.round, report, success, complete],
            )?;
        }
        self.publish(s, issue)
    }

    fn publish(&self, s: &Service, issue: i64) -> Result<()> {
        let mut db = s.db.conn()?;
        let (attempt,n,report,ok,complete):(i64,i64,String,bool,bool)=db.query_row(
            "SELECT attempt,round,report,success,complete FROM mission_rounds WHERE mission=? AND published=0 ORDER BY attempt LIMIT 1",
            [self.id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
        ensure!(self.live(s), "interrupted");
        let key = format!("{}-handoff-{attempt}", self.key);
        authority::authorize(
            s,
            issue,
            attempt,
            "master",
            "handoff",
            &crate::process::hash(&report),
        )
        .context("handoff policy denied")?;
        ensure!(self.live(s), "interrupted");
        control::comment(&s.cfg, issue, &key, &report).context("sync private handoff")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let state = if !ok {
            "blocked"
        } else if complete || n >= self.target {
            "done"
        } else {
            "queued"
        };
        let changed = tx.execute(
            "UPDATE missions SET state=?,round=?,last=?,updated=?
          WHERE id=? AND revision=? AND state='running' AND attempt=?",
            params![
                state,
                if ok { n } else { n - 1 },
                report,
                now(),
                self.id,
                self.revision,
                self.attempt
            ],
        )?;
        if changed == 1 {
            tx.execute(
                "UPDATE mission_rounds SET published=1 WHERE mission=? AND attempt=?",
                params![self.id, attempt],
            )?;
            notice(
                s,
                &tx,
                self.id,
                &format!(
                    "PERFIT-DEV #{issue} · {state}\n{}\nhttps://github.com/{}/issues/{issue}",
                    clip(&report, 1500),
                    control::REPOSITORY
                ),
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

pub fn start(s: &Service, once: bool) -> Result<()> {
    if s.cfg.supervisor.direct_write_all_repositories {
        let cwd = std::path::Path::new(&s.cfg.repositories[0].path);
        let roots = codex::direct_roots(&s.cfg, cwd)?;
        eprintln!(
            "Direct master: {} configured checkout write roots.",
            roots.len() + 1
        );
    }
    if uses(&s.cfg, Provider::Grok) {
        native::check_grok(&s.cfg)?;
    }
    if uses(&s.cfg, Provider::Antigravity) {
        native::check_antigravity(&s.cfg)?;
    }
    if uses(&s.cfg, Provider::Codex) {
        login::ensure_login(&s.cfg, !once)?;
        eprintln!(
            "Codex configuration: model={}, effort={}",
            if s.cfg.codex.model.is_empty() {
                "default"
            } else {
                &s.cfg.codex.model
            },
            if s.cfg.codex.reasoning_effort.is_empty() {
                "default"
            } else {
                &s.cfg.codex.reasoning_effort
            }
        );
    }
    eprintln!("Default supervisor CLI: {}", s.cfg.agent.provider.label());
    run(s, once)
}

pub fn run(s: &Service, once: bool) -> Result<()> {
    init(s)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(s.db.path.with_file_name("supervisor.lock"))?;
    lock.try_lock()
        .context("supervisor already active for this runtime")?;
    let mut db = s.db.conn()?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let recovery_time = now();
    permission::discard(&tx)?;
    tx.execute("DELETE FROM supervisor_live_sessions", [])?;
    tx.execute(
        "UPDATE mission_turns SET state='interrupted',finished=? WHERE state='running'",
        [&recovery_time],
    )?;
    tx.execute("INSERT INTO mission_notices(bot,owner,message)
        SELECT bot,owner,'上次 CLI 会话被中断，操作可能已部分执行。请检查后再继续，未自动重跑。' FROM supervisor_active_turn",[])?;
    tx.execute(
        "UPDATE supervisor_progress SET final_notice=(SELECT max(id) FROM mission_notices
         WHERE bot=supervisor_progress.bot AND owner=supervisor_progress.owner AND mission IS NULL),
         next_at=0 WHERE final_notice IS NULL AND NOT EXISTS (
           SELECT 1 FROM supervisor_issue_progress i WHERE i.progress_id=supervisor_progress.id)",
        [],
    )?;
    tx.execute("DELETE FROM supervisor_release_context", [])?;
    tx.execute("DELETE FROM supervisor_active_turn", [])?;
    tx.execute(
        "UPDATE supervisor_publications SET status='interrupted' WHERE status='running'",
        [],
    )?;
    if !s.cfg.supervisor.issue_notifications() {
        tx.execute("INSERT INTO mission_notices(bot,owner,mission,message)
            SELECT bot,owner,id,'执行进程中断，任务已暂停。检查工作树后请用 /issues 查看任务，再用 /issue #编号 继续。' FROM missions WHERE state='running'",[])?;
    }
    tx.execute(
        "UPDATE missions SET state='paused',revision=revision+1 WHERE state='running'",
        [],
    )?;
    tx.commit()?;
    journal::recover(s, &db, &recovery_time);
    if once {
        chat::answer_one(s)?;
        return dispatch(s, true);
    }
    eprintln!(
        "Supervisor ready: {} projects, {} authorized user(s), GitHub intake: {}.",
        s.cfg.repositories.len(),
        s.cfg.telegram.as_ref().unwrap().allowed_user_ids.len(),
        s.cfg.supervisor.github_intake
    );
    std::thread::scope(|scope| {
        scope.spawn(|| chat::serve(s));
        let result = if s.cfg.supervisor.native_codex {
            native_dispatch(s)
        } else {
            dispatch(s, false)
        };
        STOP.store(true, Ordering::Relaxed);
        result
    })
}

fn dispatch(s: &Service, once: bool) -> Result<()> {
    let mut db = s.db.conn()?;
    let mut checked = None::<std::time::Instant>;
    let interval = Duration::from_secs(
        s.cfg
            .telegram
            .as_ref()
            .context("missing Telegram configuration")?
            .issue_poll_seconds,
    );
    while !STOP.load(Ordering::Relaxed) {
        if s.cfg.supervisor.github_intake && checked.is_none_or(|at| at.elapsed() >= interval) {
            if let Err(e) = intake(s) {
                eprintln!("Private issue intake: {e}");
                if once {
                    return Err(e);
                }
            }
            checked = Some(std::time::Instant::now());
        }
        if let Some(job) = claim(s, None)? {
            run_job(s, &mut db, job, Some(interval), once)?;
        } else if !once {
            std::thread::sleep(Duration::from_secs(1))
        }
        if once {
            break;
        }
    }
    Ok(())
}

fn run_job(
    s: &Service,
    db: &mut rusqlite::Connection,
    job: Mission,
    interval: Option<Duration>,
    once: bool,
) -> Result<()> {
    let result = job.execute(s, interval);
    let mut failed = None;
    if let Err(error) = result {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute("UPDATE missions SET state='blocked',updated=? WHERE id=? AND revision=? AND state='running'",
                    params![now(),job.id,job.revision])?==1{
                    let hint = if s.cfg.supervisor.github_status {
                        "请在对应 PERFIT-DEV Issue 下评论 /retry 重试。"
                    } else {
                        "请用 /issues 查看任务，再用 /issue #编号 继续。"
                    };
                    notice(s,&tx,job.id,&format!("任务 {} 暂停：{}。{hint}",job.id,clip(&error.to_string(),150)))?;
                    failed=Some(error);
                }
        tx.commit()?;
    }
    if interval.is_some() && s.cfg.supervisor.github_status {
        if let Some(issue) =
            db.query_row("SELECT issue FROM missions WHERE id=?", [job.id], |r| {
                r.get::<_, Option<i64>>(0)
            })?
        {
            if let Err(e) = control::status::sync(s, issue, job.id) {
                eprintln!("PERFIT-DEV #{issue} status pending: {e}");
            }
        }
    }
    journal::finish(s, db, &job);
    if let Some(error) = failed {
        if once {
            return Err(error);
        }
        eprintln!("supervisor task {}: {error:#}", job.id);
    }
    Ok(())
}

// One owner for GitHub intake, label projection and comment cursors.
// Only CLI execution occupies a slot. Keep polling even at capacity.
fn native_dispatch(s: &Service) -> Result<()> {
    use std::{thread, time::Instant};
    let limit = s.cfg.supervisor.max_concurrent_issues;
    let interval = Duration::from_secs(
        s.cfg
            .telegram
            .as_ref()
            .context("missing Telegram configuration")?
            .issue_poll_seconds,
    );
    eprintln!(
        "Native CLI supervisor: independent Telegram Main, {limit} Issue slots, polling every {}s.",
        interval.as_secs()
    );
    thread::scope(|scope| {
        let mut running = BTreeMap::<i64, thread::ScopedJoinHandle<'_, Result<()>>>::new();
        let mut next = Instant::now();
        let result = (|| -> Result<()> {
            while !STOP.load(Ordering::Relaxed) {
                while let Some(id) = running
                    .iter()
                    .find(|(_, h)| h.is_finished())
                    .map(|(id, _)| *id)
                {
                    running
                        .remove(&id)
                        .unwrap()
                        .join()
                        .map_err(|_| anyhow::anyhow!("Issue worker panicked"))??;
                    next = Instant::now();
                }
                if Instant::now() >= next {
                    let mut eligible = if s.cfg.supervisor.github_intake {
                        match intake(s) {
                            Ok(ids) => Some(ids),
                            Err(e) => {
                                eprintln!("Private issue intake: {e}");
                                Some(Vec::new())
                            }
                        }
                    } else {
                        None
                    };
                    next = Instant::now() + interval;
                    if let Some(ids) = &mut eligible {
                        ids.retain(|id| !running.contains_key(id));
                    } else if !running.is_empty() {
                        // No GitHub source: only drain historical local jobs.
                        eligible = Some(Vec::new());
                    }
                    while running.len() < limit && !STOP.load(Ordering::Relaxed) {
                        if eligible.as_ref().is_some_and(Vec::is_empty) {
                            break;
                        }
                        let Some(job) = claim(s, eligible.as_deref())? else {
                            break;
                        };
                        if let Some(ids) = &mut eligible {
                            ids.retain(|id| *id != job.id);
                        } else {
                            eligible = Some(Vec::new())
                        }
                        eprintln!(
                            "Issue #{} started ({}/{limit})",
                            job.issue.unwrap_or_default(),
                            running.len() + 1
                        );
                        running.insert(
                            job.id,
                            scope.spawn(move || run_job(s, &mut s.db.conn()?, job, None, false)),
                        );
                        // Reflect the whole batch in a single follow-up poll.
                        next = Instant::now() + Duration::from_secs(1);
                    }
                }
                thread::sleep(Duration::from_millis(200));
            }
            Ok(())
        })();
        STOP.store(true, Ordering::Relaxed);
        result
    })
}
