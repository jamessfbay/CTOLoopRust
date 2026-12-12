use anyhow::{ensure, Result};
use clap::{Parser, Subcommand};
use ctoloop_rust::{
    production,
    service::{Service, STOP},
};
use std::{path::PathBuf, sync::atomic::Ordering};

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
    /// Reserved compatibility entry. Unavailable in this build.
    SecurityAudit {
        #[arg(long)]
        repository: Option<String>,
        #[arg(long)]
        profile: Option<String>,
        #[arg(long)]
        scope: Vec<String>,
        #[arg(long)]
        budget: Option<u64>,
        #[arg(long)]
        issue: Option<i64>,
        #[arg(long)]
        publish: bool,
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
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}
fn main() -> Result<()> {
    let args = Cli::parse();
    if matches!(args.command, Action::SecurityAudit { .. }) {
        anyhow::bail!("security-audit unavailable. No audit was performed.")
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
        } => println!(
            "{}",
            s.context(s.cfg.repo(repository.as_deref())?).report(
                Some(pr),
                None,
                true,
                publish,
                json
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
        Action::Watch => {
            // Only atomic stores are performed in signal handlers.
            unsafe {
                libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
                libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
            }
            s.watch()?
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
        Action::SecurityAudit { .. } => unreachable!(),
    }
    Ok(())
}
