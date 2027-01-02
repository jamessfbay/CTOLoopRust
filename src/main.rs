use anyhow::{ensure, Result};
use clap::{Parser, Subcommand};
use ctoloop_rust::{
    production, rsi,
    security::Profile,
    service::{Service, STOP},
    telegram,
};
use std::{
    io::{self, Read},
    path::PathBuf,
    sync::atomic::Ordering,
};

#[derive(Parser)]
#[command(
    name = "ctoloop",
    version,
    about = "Event-driven local delivery with durable GitHub workflows"
)]
struct Cli {
    #[arg(
        long,
        env = "CTOLOOP_CONFIG",
        default_value = "config.toml",
        global = true
    )]
    config: PathBuf,
    #[arg(long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Serve a repository's bounded repair policy through PERFITRSI.
    Rsi {
        #[arg(long)]
        repository: Option<String>,
        #[command(subcommand)]
        command: RsiAction,
    },
    /// Authenticate a configured repository and Codex interactively.
    Auth {
        #[arg(long)]
        list: bool,
        #[arg(long)]
        force: bool,
        selection: Option<String>,
    },
    /// Check configured tools and repository origins.
    Doctor,
    /// Check prerequisites and install the configured issue labels.
    Bootstrap,
    /// Poll ready issues once. Durable mode enqueues jobs for watch or drain.
    Once {
        #[arg(long)]
        issue: Option<i64>,
        #[arg(long)]
        repository: Option<String>,
    },
    /// Process an explicitly authorized issue.
    PatchIssue {
        #[arg(long)]
        issue: i64,
        #[arg(long)]
        repository: Option<String>,
    },
    /// Review an existing PR in read-only mode.
    ReviewPr {
        #[arg(long)]
        pr: i64,
        #[arg(long)]
        repository: Option<String>,
        #[arg(long)]
        publish: bool,
        #[arg(long)]
        json: bool,
        /// Check newly introduced npm lockfile findings using Cloudflare's supply-chain rules.
        #[arg(long)]
        cloudflare_supply_chain: bool,
    },
    /// Read existing failed-run logs without starting any CI job.
    DiagnoseCi {
        #[arg(long)]
        run_id: Option<i64>,
        #[arg(long)]
        pr: Option<i64>,
        #[arg(long)]
        repository: Option<String>,
        #[arg(long)]
        publish: bool,
        #[arg(long)]
        json: bool,
    },
    /// Check tracked credential paths and known Rust dependency advisories.
    SecurityAudit {
        #[arg(long)]
        repository: Option<String>,
        #[arg(long)]
        profile: Option<Profile>,
        /// Git commit or ref in the configured local checkout.
        #[arg(long, default_value = "HEAD")]
        revision: String,
        #[arg(long)]
        scope: Vec<String>,
        /// Apply the Cloudflare supply-chain checklist to tracked npm lockfiles.
        #[arg(long)]
        cloudflare_supply_chain: bool,
        /// Legacy agent invocation limit. This command does not invoke an agent.
        #[arg(long, hide = true)]
        budget: Option<u64>,
        #[arg(long)]
        issue: Option<i64>,
        #[arg(long)]
        publish: bool,
        #[arg(long)]
        json: bool,
    },
    /// Validate and register an existing Cloudflare audit report bundle.
    SecurityAuditImport {
        /// Directory containing the original Cloudflare audit artifacts.
        #[arg(long)]
        directory: PathBuf,
        #[arg(long)]
        repository: Option<String>,
        /// Expected Git commit or ref in the configured checkout.
        #[arg(long, default_value = "HEAD")]
        revision: String,
        /// Expected audit profile, if one was selected outside CTOLoopRust.
        #[arg(long)]
        profile: Option<Profile>,
        /// Associate the import with a GitHub Issue number in local history.
        #[arg(long)]
        issue: Option<i64>,
        #[arg(long)]
        json: bool,
    },
    /// Synchronize files from the configured production branch.
    Update {
        #[arg(long)]
        repository: Option<String>,
    },
    /// Poll GitHub and run active durable workers until stopped.
    Watch,
    /// Internal stdio tool for a single authenticated Codex turn.
    #[command(hide = true)]
    MasterReleaseTool { nonce: String },
    #[command(hide = true)]
    NativeDelegationTool { directory: PathBuf, tool: String },
    /// Run the private issue supervisor separately from Telegram long polling.
    Supervise {
        /// Run at most one queued round, then exit.
        #[arg(long)]
        once: bool,
        /// Check the control repository and Codex CLI without running a task.
        #[arg(long, conflicts_with = "once")]
        check: bool,
    },
    /// Serve the Telegram Issue bot and poll for subscribed Issue changes.
    Telegram {
        /// Process one batch of Telegram updates and Issue notifications.
        #[arg(long)]
        once: bool,
    },
    /// Process a bounded number of due jobs, then exit.
    Drain {
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Display recent runs or decisions.
    History {
        #[arg(long)]
        run_id: Option<i64>,
    },
    /// Show receipts, tasks and model spend.
    Evidence {
        #[arg(long)]
        run_id: i64,
    },
    /// Resume a stopped issue job from its saved checkpoint.
    RetryIssue {
        #[arg(long)]
        id: String,
    },
    /// Resume a stopped production job.
    RetryProduction {
        #[arg(long)]
        id: String,
    },
    /// Inspect a durable job.
    WorkflowStatus {
        #[arg(long)]
        id: String,
    },
    /// Wake an active watcher with an idempotent event.
    WorkflowEvent {
        #[arg(long)]
        id: String,
        #[arg(long)]
        key: String,
        #[arg(long = "type")]
        event_type: String,
        #[arg(long)]
        resource: String,
        #[arg(long, default_value = "{}")]
        payload_json: String,
    },
}
#[derive(Subcommand)]
enum RsiAction {
    /// Register the current repair settings as the host baseline and emit a bind command.
    Init {
        #[arg(long)]
        baseline: String,
        #[arg(long)]
        epoch: String,
    },
    /// Page through failed deliveries on the current baseline, excluding canaries.
    LearningQueue {
        #[arg(long, default_value_t = 0)]
        after: i64,
    },
    /// Export a scoped, redacted repair failure for NOX learning.
    LearningEvent {
        #[arg(long)]
        run_id: i64,
    },
    /// Show the host's active strategy, canary and pending evaluation jobs.
    Status,
    /// Read one PERFITRSI host dispatch on stdin and return its receipt.
    Dispatch,
    /// Stage a frozen, independently measured paired evaluation from stdin.
    StagePanel,
    /// Submit a cumulative, independently measured canary safety panel from stdin.
    Monitor,
    /// Forward new failure signals and drive one native PERFITRSI worker step.
    Advance {
        #[arg(long)]
        engine: PathBuf,
        #[arg(long)]
        database: PathBuf,
    },
}

fn rsi_input() -> Result<serde_json::Value> {
    let mut input = String::new();
    io::stdin()
        .take(4 * 1024 * 1024 + 1)
        .read_to_string(&mut input)?;
    ensure!(
        input.len() <= 4 * 1024 * 1024,
        "PERFITRSI input exceeded 4 MiB"
    );
    Ok(serde_json::from_str(&input)?)
}
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}
fn handle_stop_signals() {
    // Only atomic stores are performed in signal handlers.
    unsafe {
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
    }
}
fn main() -> Result<()> {
    let args = Cli::parse();
    if let Action::NativeDelegationTool { directory, tool } = &args.command {
        return ctoloop_rust::supervisor::serve_delegation_tool(directory, tool);
    }
    let s = Service::new(&args.config)?;
    if args.verbose {
        eprintln!(
            "database {} / {} repositories",
            s.db.path.display(),
            s.cfg.repositories.len()
        );
    }
    match args.command {
        Action::Rsi {
            repository,
            command,
        } => {
            let repo = s.cfg.repo(repository.as_deref())?;
            let reply = match command {
                RsiAction::Init { baseline, epoch } => {
                    rsi::initialize(&s.db, repo, &s.cfg, &baseline, &epoch)?
                }
                RsiAction::LearningQueue { after } => rsi::learning_queue(&s.db, repo, after)?,
                RsiAction::LearningEvent { run_id } => rsi::learning_event(&s.db, repo, run_id)?,
                RsiAction::Status => rsi::status(&s.db, repo)?,
                RsiAction::Dispatch => rsi::dispatch(&s.db, repo, &rsi_input()?)?,
                RsiAction::StagePanel => rsi::stage_panel(&s.db, repo, &rsi_input()?)?,
                RsiAction::Monitor => rsi::monitor(&s.db, repo, &rsi_input()?)?,
                RsiAction::Advance { engine, database } => {
                    rsi::advance(&s.db, repo, &engine, &database, &args.config)?
                }
            };
            println!("{}", serde_json::to_string_pretty(&reply)?);
        }
        Action::Doctor | Action::Bootstrap => {
            for r in &s.cfg.repositories {
                s.context(r)
                    .doctor(matches!(args.command, Action::Bootstrap))?;
                println!("{} OK", r.repository)
            }
        }
        Action::Once { issue, repository } => println!(
            "Processed {} issue(s)",
            s.poll(repository.as_deref(), issue)?
        ),
        Action::PatchIssue { issue, repository } => println!(
            "Processed {} issue(s)",
            s.poll(repository.as_deref(), Some(issue))?
        ),
        Action::ReviewPr {
            pr,
            repository,
            publish,
            json,
            cloudflare_supply_chain,
        } => println!(
            "{}",
            s.context(s.cfg.repo(repository.as_deref())?).review_pr(
                pr,
                publish,
                json,
                cloudflare_supply_chain
            )?
        ),
        Action::DiagnoseCi {
            run_id,
            pr,
            repository,
            publish,
            json,
        } => println!(
            "{}",
            s.context(s.cfg.repo(repository.as_deref())?)
                .report(pr, run_id, false, publish, json)?
        ),
        Action::Update { repository } => println!(
            "{}",
            production::manual(s.cfg.repo(repository.as_deref())?)?
        ),
        Action::Auth {
            list,
            force,
            selection,
        } => ctoloop_rust::auth::login(&s.cfg, list, force, selection)?,
        Action::MasterReleaseTool { nonce } => ctoloop_rust::supervisor::serve_tool(&s, &nonce)?,
        Action::NativeDelegationTool { .. } => unreachable!(),
        Action::Supervise { once, check } => {
            handle_stop_signals();
            if check {
                ctoloop_rust::supervisor::check(&s)?;
            } else {
                ctoloop_rust::supervisor::start(&s, once)?
            }
        }
        Action::Watch => {
            handle_stop_signals();
            s.watch()?
        }
        Action::Telegram { once } => {
            handle_stop_signals();
            telegram::run(&s, once)?
        }
        Action::Drain { limit } => {
            ensure!(s.cfg.workflow.durable(), "durable runtime disabled");
            s.observe()?;
            let mut n = 0;
            while n < limit && s.tick()? {
                n += 1
            }
            println!("Processed {n} job(s)");
        }
        Action::History { run_id } => {
            for line in s.db.history(run_id)? {
                println!("{line}")
            }
        }
        Action::Evidence { run_id } => {
            println!("{}", serde_json::to_string_pretty(&s.db.report(run_id)?)?)
        }
        Action::RetryIssue { id } => s.retry_issue(&id)?,
        Action::RetryProduction { id } => s.retry(&id)?,
        Action::WorkflowStatus { id } => {
            println!("{}", serde_json::to_string_pretty(&s.db.status(&id)?)?)
        }
        Action::WorkflowEvent {
            id,
            key,
            event_type,
            resource,
            payload_json,
        } => {
            s.db.status(&id)?;
            println!(
                "{}",
                serde_json::json!({"accepted":s.db.notify(&id,&key,&event_type,&resource,serde_json::from_str(&payload_json)?)?})
            )
        }
        Action::SecurityAudit {
            repository,
            profile,
            revision,
            scope,
            cloudflare_supply_chain,
            budget,
            issue,
            publish,
            json,
        } => {
            ensure!(
                budget.is_none(),
                "remove --budget. Local checks do not invoke agents"
            );
            ensure!(!publish || issue.is_some(), "--publish requires --issue");
            let context = s.context(s.cfg.repo(repository.as_deref())?);
            let mut audit = s.cfg.security_audit.clone();
            audit.cloudflare_supply_chain |= cloudflare_supply_chain;
            let mut report = ctoloop_rust::security::scan(
                context.repo.cwd(),
                &revision,
                &audit,
                profile.unwrap_or(audit.default_profile),
                &scope,
            )?;
            report.persist(
                std::path::Path::new(&s.cfg.security_audit.state_root),
                &context.repo.repository,
            )?;
            println!(
                "{}",
                if json {
                    serde_json::to_string_pretty(&report)?
                } else {
                    report.text()
                }
            );
            if publish {
                context.publish_audit_summary(issue.unwrap(), &report)?;
            }
            ensure!(report.passed(), "security checks reported findings");
        }
        Action::SecurityAuditImport {
            directory,
            repository,
            revision,
            profile,
            issue,
            json,
        } => {
            let repo = s.cfg.repo(repository.as_deref())?;
            let summary = ctoloop_rust::security::cloudflare::inspect(
                repo,
                &s.cfg.security_audit,
                &directory,
                &revision,
                profile,
            )?;
            let id = summary.record(&s.db, issue)?;
            println!(
                "{}",
                if json {
                    serde_json::to_string_pretty(
                        &serde_json::json!({"run_id":id,"summary":summary}),
                    )?
                } else {
                    summary.text(id)
                }
            );
        }
    }
    Ok(())
}
