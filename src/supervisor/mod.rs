//! Private issue missions use a separate queue from the existing PR delivery service.
mod authority;
mod chat;
mod codex;
mod control;
mod intent;
mod login;
mod messages;
mod progress;
mod publish;
mod round;
mod workspace;

use crate::{
    config::Config,
    db::now,
    process::clip,
    service::{Service, STOP},
};
use anyhow::{ensure, Context, Result};
use messages::notice;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs::OpenOptions, sync::atomic::Ordering, time::Duration};

pub use messages::ingest;
pub(crate) use messages::{ingest_attachment, private_sender};
pub use publish::serve_tool;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    pub direct_master: bool,
    pub direct_write_all_repositories: bool,
    pub publish: publish::Settings,
    pub github_intake: bool,
    pub github_status: bool,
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
            direct_write_all_repositories: false,
            publish: Default::default(),
            github_intake: false,
            github_status: false,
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
                && (1..=6).contains(&self.max_workers_per_project)
                && (10..=86400).contains(&self.round_timeout_seconds),
            "invalid supervisor bounds"
        );
        ensure!(
            !cfg.repositories.is_empty()
                && cfg.repositories.iter().all(|r| !r.validation.is_empty()),
            "supervised projects require validation commands"
        );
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
    s.db.conn()?.execute_batch(include_str!("schema.sql"))?;
    Ok(())
}

pub fn check(s: &Service) -> Result<()> {
    init(s)?;
    login::ensure_login(&s.cfg, true)?;
    for repo in &s.cfg.repositories {
        ensure!(
            std::path::Path::new(&repo.path).join(".git").exists(),
            "checkout missing for {}",
            repo.repository
        );
    }
    let mut cmd = crate::process::clean(
        &s.cfg.codex.executable,
        std::path::Path::new(&s.cfg.repositories[0].path),
        &s.cfg.repositories[0],
    );
    let help = crate::process::run(cmd.args(["exec", "--help"]), "", 10)?.checked()?;
    if !s.cfg.codex.reasoning_effort.is_empty() {
        ensure!(
            help.contains("--effort"),
            "configured Codex CLI lacks --effort"
        );
    }
    for flag in [
        "--ignore-user-config",
        "--ignore-rules",
        "--ephemeral",
        "--json",
        "resume",
    ] {
        ensure!(help.contains(flag), "configured Codex CLI lacks {flag}");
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
        "Private {} and Codex CLI checked; {} configured projects. No task started.",
        control::REPOSITORY,
        s.cfg.repositories.len()
    );
    Ok(())
}

fn intake(s: &Service) -> Result<()> {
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
        inbox.reconcile(s, bot, owner)?;
        if s.cfg.supervisor.issue_notifications() {
            inbox.notify_changes(&mut db, bot, owner)?;
        }
    }
    Ok(())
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

fn claim(s: &Service) -> Result<Option<Mission>> {
    let mut db = s.db.conn()?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row = tx
        .query_row(
            "SELECT id,issue,goal,creation_key,revision,round,target,attempt,last,owner
        FROM missions WHERE state='queued' ORDER BY updated,id LIMIT 1",
            [],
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

    fn execute(&self, s: &Service, interval: Duration) -> Result<()> {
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
        if !s.cfg.supervisor.github_status {
            return self.execute_issue(s, issue);
        }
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
                        intake(s)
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
    tx.execute(
        "UPDATE mission_turns SET state='interrupted',finished=? WHERE state='running'",
        [now()],
    )?;
    tx.execute("INSERT INTO mission_notices(bot,owner,message)
        SELECT bot,owner,'上次 Codex 会话被中断，操作可能已部分执行。请检查后再继续，未自动重跑。' FROM supervisor_active_turn",[])?;
    tx.execute(
        "UPDATE supervisor_progress SET final_notice=(SELECT max(id) FROM mission_notices
         WHERE bot=supervisor_progress.bot AND owner=supervisor_progress.owner AND mission IS NULL),
         next_at=0 WHERE final_notice IS NULL",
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
        let result = dispatch(s, false);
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
        if let Some(job) = claim(s)? {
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
            if s.cfg.supervisor.github_status {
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
            if let Some(error) = failed {
                if once {
                    return Err(error);
                }
                eprintln!("supervisor task {}: {error:#}", job.id);
            }
        } else if !once {
            std::thread::sleep(Duration::from_secs(1))
        }
        if once {
            break;
        }
    }
    Ok(())
}
