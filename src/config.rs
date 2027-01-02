use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Check {
    pub name: String,
    pub argv: Vec<String>,
    pub timeout_seconds: u64,
    pub expand_globs: bool,
}
impl Default for Check {
    fn default() -> Self {
        Self {
            name: "".into(),
            argv: vec![],
            timeout_seconds: 1200,
            expand_globs: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Github {
    pub repository: String,
    pub auth_user: String,
    pub auth_config_dir: String,
    pub token_env: String,
    pub ready_label: String,
    pub working_label: String,
    pub pr_label: String,
    pub failed_label: String,
    pub max_issues_per_poll: u64,
    pub observe_checks: bool,
    pub gh_executable: String,
}
impl Default for Github {
    fn default() -> Self {
        Self {
            repository: "".into(),
            auth_user: "".into(),
            auth_config_dir: "".into(),
            token_env: "".into(),
            ready_label: "agent:ready".into(),
            working_label: "agent:working".into(),
            pr_label: "agent:pr-open".into(),
            failed_label: "agent:failed".into(),
            max_issues_per_poll: 1,
            observe_checks: true,
            gh_executable: "gh".into(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Repo {
    pub provider: Option<Provider>,
    pub model: String,
    pub reasoning_effort: String,
    pub worker_model: String,
    pub worker_reasoning_effort: String,
    pub max_workers: Option<usize>,
    pub repository: String,
    pub path: String,
    pub worktree_root: String,
    pub base_branch: String,
    pub branch_prefix: String,
    pub production_path: String,
    pub production_checkout_path: String,
    pub git_user_name: String,
    pub git_user_email: String,
    pub validation: Vec<Check>,
    pub production_commands: Vec<Check>,
    pub health_checks: Vec<Check>,
    pub frozen_paths: Vec<String>,
    pub score_command: String,
    pub minimize_score: bool,
    pub github: Github,
    pub rsi: Option<crate::rsi::Scope>,
}
impl Default for Repo {
    fn default() -> Self {
        Self {
            provider: None,
            model: String::new(),
            reasoning_effort: String::new(),
            worker_model: String::new(),
            worker_reasoning_effort: String::new(),
            max_workers: None,
            repository: "".into(),
            path: "".into(),
            worktree_root: "/tmp/ctoloop-worktrees".into(),
            base_branch: "main".into(),
            branch_prefix: "codex/issue-".into(),
            production_path: "".into(),
            production_checkout_path: "".into(),
            git_user_name: "CTOLoop".into(),
            git_user_email: "ctoloop@localhost".into(),
            validation: Default::default(),
            production_commands: Default::default(),
            health_checks: Default::default(),
            frozen_paths: vec![],
            score_command: "".into(),
            minimize_score: false,
            github: Default::default(),
            rsi: None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Runtime {
    pub enabled: bool,
    pub heartbeat_seconds: u64,
    pub lease_seconds: u64,
    pub stalled_after_seconds: u64,
    pub max_recovery_attempts: u64,
    pub max_execution_attempts: u64,
    pub retry_backoff_seconds: u64,
    pub poll_fallback_seconds: u64,
    pub max_wait_hours: u64,
}
impl Default for Runtime {
    fn default() -> Self {
        Self {
            enabled: true,
            heartbeat_seconds: 300,
            lease_seconds: 900,
            stalled_after_seconds: 1800,
            max_recovery_attempts: 3,
            max_execution_attempts: 6,
            retry_backoff_seconds: 120,
            poll_fallback_seconds: 600,
            max_wait_hours: 72,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Oracle {
    pub enabled: bool,
    pub freeze_before_execution: bool,
    pub require_receipt: bool,
    pub rerun_before_acceptance: bool,
}
impl Default for Oracle {
    fn default() -> Self {
        Self {
            enabled: false,
            freeze_before_execution: true,
            require_receipt: true,
            rerun_before_acceptance: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Blueprint {
    pub enabled: bool,
    pub auto_decompose: bool,
    pub max_items: u64,
    pub max_depth: u64,
    pub enforce_owned_paths: bool,
    pub verify_lean: bool,
}
impl Default for Blueprint {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_decompose: true,
            max_items: 20,
            max_depth: 3,
            enforce_owned_paths: true,
            verify_lean: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Strategy {
    pub default: String,
    pub auto_select: bool,
    pub allow_parallel: bool,
    pub max_workers: u64,
}
impl Default for Strategy {
    fn default() -> Self {
        Self {
            default: "single".into(),
            auto_select: true,
            allow_parallel: false,
            max_workers: 3,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Compete {
    pub enabled: bool,
    pub trigger_after_failures: u64,
    pub max_candidates: u64,
    pub blind_review: bool,
}
impl Default for Compete {
    fn default() -> Self {
        Self {
            enabled: false,
            trigger_after_failures: 2,
            max_candidates: 3,
            blind_review: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Looper {
    pub enabled: bool,
    pub replan_after_stalls: u64,
    pub pause_after_stalls: u64,
    pub require_new_evidence: bool,
    pub prevent_repeated_strategy: bool,
}
impl Default for Looper {
    fn default() -> Self {
        Self {
            enabled: false,
            replan_after_stalls: 2,
            pause_after_stalls: 3,
            require_new_evidence: true,
            prevent_repeated_strategy: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Budget {
    pub max_agent_calls_per_issue: u64,
    pub max_tokens_per_issue: u64,
    pub max_runtime_minutes: u64,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Knowledge {
    pub enabled: bool,
    pub record_failures: bool,
    pub record_accepted_solutions: bool,
}
impl Default for Knowledge {
    fn default() -> Self {
        Self {
            enabled: false,
            record_failures: true,
            record_accepted_solutions: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Production {
    pub durable_update: bool,
    pub verify_after_update: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Workflow {
    pub enabled: bool,
    pub independent_verifier: bool,
    pub decision_log: bool,
    pub max_iterations: u64,
    pub implementation_model: String,
    pub verifier_model: String,
    pub runtime: Runtime,
    pub oracle: Oracle,
    pub blueprint: Blueprint,
    pub strategy: Strategy,
    pub compete: Compete,
    pub looper: Looper,
    pub budget: Budget,
    pub knowledge: Knowledge,
    pub production: Production,
}
impl Default for Workflow {
    fn default() -> Self {
        Self {
            enabled: false,
            independent_verifier: true,
            decision_log: true,
            max_iterations: 2,
            implementation_model: "".into(),
            verifier_model: "".into(),
            runtime: Default::default(),
            oracle: Default::default(),
            blueprint: Default::default(),
            strategy: Default::default(),
            compete: Default::default(),
            looper: Default::default(),
            budget: Default::default(),
            knowledge: Default::default(),
            production: Default::default(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Automation {
    pub agent_name: String,
    pub agent_icon: String,
    pub create_draft_pr: bool,
    pub enable_auto_merge: bool,
    pub merge_method: String,
    pub delete_branch_after_merge: bool,
    pub allowed_issue_authors: Vec<String>,
    pub protected_paths: Vec<String>,
    pub max_issue_images: u64,
    pub max_issue_image_bytes: u64,
}
impl Default for Automation {
    fn default() -> Self {
        Self {
            agent_name: "CTOLoop".into(),
            agent_icon: "🤖".into(),
            create_draft_pr: false,
            enable_auto_merge: false,
            merge_method: "squash".into(),
            delete_branch_after_merge: true,
            allowed_issue_authors: vec![],
            protected_paths: vec![],
            max_issue_images: 4,
            max_issue_image_bytes: 15000000,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Scheduler {
    pub max_parallel_repositories: u64,
    pub poll_seconds: u64,
}
impl Default for Scheduler {
    fn default() -> Self {
        Self {
            max_parallel_repositories: 2,
            poll_seconds: 60,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ReadOnlyRunner {
    pub repository: String,
    pub binary: PathBuf,
    pub config: PathBuf,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Codex {
    pub read_only_runner: Option<ReadOnlyRunner>,
    pub executable: String,
    pub model: String,
    pub reasoning_effort: String,
    pub timeout_seconds: u64,
    pub sandbox: String,
    pub approval_policy: String,
}
impl Default for Codex {
    fn default() -> Self {
        Self {
            read_only_runner: None,
            executable: "codex".into(),
            model: "".into(),
            reasoning_effort: String::new(),
            timeout_seconds: 3600,
            sandbox: "workspace-write".into(),
            approval_policy: "never".into(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Gstack {
    pub enabled: bool,
    pub skill_root: String,
    pub state_root: String,
    pub fallback_to_codex: bool,
    pub review_skills: Vec<String>,
    pub ci_skills: Vec<String>,
    pub implementation_skills: Vec<String>,
}
impl Default for Gstack {
    fn default() -> Self {
        Self {
            enabled: false,
            skill_root: "~/.codex/skills".into(),
            state_root: "state/gstack".into(),
            fallback_to_codex: true,
            review_skills: vec!["review".into()],
            ci_skills: vec!["investigate".into()],
            implementation_skills: vec!["review".into(), "health".into()],
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Audit {
    pub enabled: bool,
    pub issue_label: String,
    pub default_profile: crate::security::Profile,
    pub advisory_db: Option<PathBuf>,
    pub skill_root: Option<String>,
    pub state_root: String,
    pub publish_issue_summary: bool,
    pub cloudflare_supply_chain: bool,
}
impl Default for Audit {
    fn default() -> Self {
        Self {
            enabled: false,
            issue_label: "security:audit".into(),
            default_profile: Default::default(),
            advisory_db: None,
            skill_root: None,
            state_root: "state/security-audits".into(),
            publish_issue_summary: true,
            cloudflare_supply_chain: false,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Codex,
    #[serde(alias = "agy")]
    Antigravity,
    Grok,
}

impl Provider {
    pub fn key(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Grok => "grok",
            Self::Antigravity => "antigravity",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Grok => "Grok",
            Self::Antigravity => "Antigravity",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "codex" => Some(Self::Codex),
            "grok" => Some(Self::Grok),
            "antigravity" | "agy" => Some(Self::Antigravity),
            _ => None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Agent {
    pub provider: Provider,
    pub model: String,
    pub reasoning_effort: String,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Grok {
    pub executable: String,
    pub reasoning_effort: String,
    pub model: String,
}
impl Default for Grok {
    fn default() -> Self {
        Self {
            executable: "grok".into(),
            reasoning_effort: String::new(),
            model: String::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Antigravity {
    pub executable: String,
    pub reasoning_effort: String,
    pub model: String,
}

impl Default for Antigravity {
    fn default() -> Self {
        Self {
            executable: "agy".into(),
            reasoning_effort: String::new(),
            model: String::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Config {
    pub workflow: Workflow,
    pub automation: Automation,
    pub scheduler: Scheduler,
    pub codex: Codex,
    pub agent: Agent,
    pub antigravity: Antigravity,
    pub grok: Grok,
    pub gstack: Gstack,
    pub security_audit: Audit,
    pub telegram: Option<Telegram>,
    pub supervisor: crate::supervisor::Settings,
    pub repositories: Vec<Repo>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Telegram {
    pub allowed_user_ids: Vec<i64>,
    pub allow_issue_writes: bool,
    pub issue_poll_seconds: u64,
}

impl Default for Telegram {
    fn default() -> Self {
        Self {
            allowed_user_ids: vec![],
            allow_issue_writes: false,
            issue_poll_seconds: 60,
        }
    }
}

impl Workflow {
    pub fn governed(&self) -> bool {
        self.enabled
            && (self.oracle.enabled
                || self.blueprint.enabled
                || self.looper.enabled
                || self.compete.enabled
                || self.knowledge.enabled)
    }
    pub fn durable(&self) -> bool {
        self.enabled && self.runtime.enabled
    }
}
pub fn relative(p: &str) -> bool {
    !p.is_empty()
        && !p.contains(['\\', '\0'])
        && p.split('/')
            .all(|c| !matches!(c, "" | "." | "..") && !c.eq_ignore_ascii_case(".git"))
}

fn absolute(p: &mut String, root: &Path) -> Result<()> {
    if p.is_empty() {
        return Ok(());
    }
    let path = if let Some(t) = p.strip_prefix("~/") {
        PathBuf::from(std::env::var("HOME")?).join(t)
    } else {
        root.join(&*p)
    };
    *p = path
        .canonicalize()
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned();
    Ok(())
}
impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let contents = std::fs::read_to_string(path)?;
        let root = path
            .canonicalize()?
            .parent()
            .context("missing config root")?
            .to_owned();
        Self::parse(&contents, &root)
    }
    pub fn parse(contents: &str, root: &Path) -> Result<Self> {
        let mut raw: toml::Table = toml::from_str(contents)?;
        let gh = raw
            .get("github")
            .and_then(|v| v.as_table())
            .cloned()
            .unwrap_or_default();
        if !raw.contains_key("repositories") {
            let mut legacy = raw
                .get("repository")
                .and_then(|v| v.as_table())
                .context("missing repositories")?
                .clone();
            for (sec, field, name) in [
                ("validation", "commands", "validation"),
                ("production", "commands", "production_commands"),
                ("production", "health_checks", "health_checks"),
            ] {
                if let Some(v) = raw.get(sec).and_then(|v| v.get(field)) {
                    legacy.insert(name.into(), v.clone());
                }
            }
            raw.insert(
                "repositories".into(),
                toml::Value::Array(vec![legacy.into()]),
            );
        }
        for t in raw
            .get_mut("repositories")
            .and_then(|v| v.as_array_mut())
            .context("repositories array required")?
        {
            let repo = t.as_table_mut().context("invalid repository")?;
            let mut merged = gh.clone();
            if let Some(g) = repo.get("github") {
                merged.extend(g.as_table().context("invalid github section")?.clone());
            }
            repo.insert("github".into(), merged.into());
        }
        let rounds = raw
            .get("workflow")
            .and_then(|v| v.get("max_iterations"))
            .is_some();
        let sched = raw
            .get("scheduler")
            .and_then(|s| s.get("poll_seconds"))
            .is_some();
        let mut c: Self = toml::Value::Table(raw).try_into()?;
        for (key, executable, model) in [
            (
                "antigravity",
                &mut c.antigravity.executable,
                &c.antigravity.model,
            ),
            ("grok", &mut c.grok.executable, &c.grok.model),
        ] {
            ensure!(
                !executable.trim().is_empty()
                    && !executable.contains(char::is_control)
                    && !model.contains(char::is_control)
                    && !model.starts_with('-'),
                "invalid {key} executable or model"
            );
            let path = Path::new(executable);
            if path.is_relative() && path.components().count() > 1 {
                *executable = root
                    .join(path)
                    .to_str()
                    .context("invalid CLI path")?
                    .to_owned();
            }
        }
        if !sched {
            if let Some(n) = gh.get("poll_seconds").and_then(|n| n.as_integer()) {
                c.scheduler.poll_seconds = n.try_into()?
            }
        }
        let cwd = std::env::current_dir()?;
        let w = &mut c.workflow;
        let t = &w.runtime;
        if !rounds {
            if w.looper.enabled {
                w.max_iterations = w.max_iterations.max(w.looper.pause_after_stalls)
            }
            if w.compete.enabled {
                w.max_iterations = w
                    .max_iterations
                    .max(w.compete.trigger_after_failures.saturating_add(1))
            }
        }
        ensure!(
            (1..=8).contains(&w.max_iterations),
            "max_iterations out of range"
        );
        ensure!(
            t.heartbeat_seconds >= 10
                && t.lease_seconds > t.heartbeat_seconds
                && t.stalled_after_seconds >= t.lease_seconds
                && t.max_recovery_attempts <= 10
                && (1..=20).contains(&t.max_execution_attempts)
                && t.retry_backoff_seconds > 0
                && t.poll_fallback_seconds >= 10
                && (1..=87600).contains(&t.max_wait_hours)
                && t.stalled_after_seconds <= 315360000
                && t.retry_backoff_seconds <= 315360000
                && t.poll_fallback_seconds <= 315360000,
            "invalid runtime limits"
        );
        ensure!(
            (1..=100).contains(&w.blueprint.max_items)
                && (1..=32).contains(&w.blueprint.max_depth)
                && (!w.blueprint.verify_lean || w.blueprint.enabled),
            "invalid blueprint"
        );
        ensure!(
            (1..=8).contains(&w.strategy.max_workers)
                && (2..=8).contains(&w.compete.max_candidates)
                && w.compete.trigger_after_failures < 8,
            "invalid competition limits"
        );
        ensure!(
            w.looper.replan_after_stalls > 0
                && w.looper.pause_after_stalls > w.looper.replan_after_stalls
                && w.looper.pause_after_stalls <= 8,
            "invalid looper limits"
        );
        ensure!(
            w.budget.max_agent_calls_per_issue <= 10000
                && w.budget.max_runtime_minutes <= 10080
                && w.budget.max_tokens_per_issue <= 10_000_000_000,
            "invalid budget"
        );
        ensure!(
            (!w.production.durable_update || w.durable())
                && (!w.production.verify_after_update || w.production.durable_update),
            "invalid production policy"
        );
        if w.governed() {
            ensure!(
                w.independent_verifier
                    && w.oracle.freeze_before_execution
                    && w.oracle.require_receipt
                    && w.oracle.rerun_before_acceptance,
                "governed delivery requires frozen checks and verifier"
            );
            ensure!(
                !w.blueprint.enabled
                    || (w.blueprint.auto_decompose && w.blueprint.enforce_owned_paths),
                "blueprint ownership required"
            );
            ensure!(
                w.strategy.default == "single"
                    && (!w.compete.enabled || (w.strategy.auto_select && w.compete.blind_review)),
                "invalid strategy"
            );
            ensure!(
                !w.looper.enabled
                    || (w.looper.require_new_evidence && w.looper.prevent_repeated_strategy),
                "invalid looper policy"
            );
        }
        ensure!(
            matches!(
                c.automation.merge_method.as_str(),
                "merge" | "rebase" | "squash"
            ),
            "invalid merge method"
        );
        ensure!(
            matches!(c.codex.sandbox.as_str(), "workspace-write" | "read-only")
                && c.codex.approval_policy == "never",
            "unsupported sandbox or approval policy"
        );
        ensure!(
            matches!(
                c.codex.reasoning_effort.as_str(),
                "" | "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra"
            ),
            "unsupported codex.reasoning_effort"
        );
        if let Some(r) = &c.codex.read_only_runner {
            ensure!(
                r.binary.is_absolute()
                    && r.config.is_absolute()
                    && c.repositories
                        .iter()
                        .any(|repo| repo.repository == r.repository),
                "runner requires absolute paths and a configured repository"
            );
        }
        c.scheduler.poll_seconds = c.scheduler.poll_seconds.max(10);
        c.scheduler.max_parallel_repositories = c.scheduler.max_parallel_repositories.max(1);
        absolute(&mut c.gstack.skill_root, root)?;
        absolute(&mut c.gstack.state_root, root)?;
        ensure!(
            !c.security_audit.state_root.is_empty(),
            "empty security audit state root"
        );
        absolute(&mut c.security_audit.state_root, root)?;
        if let Some(path) = &mut c.security_audit.skill_root {
            ensure!(!path.is_empty(), "empty security audit skill root");
            absolute(path, root)?;
        }
        if let Some(path) = &mut c.security_audit.advisory_db {
            let mut resolved = path
                .to_str()
                .context("invalid advisory DB path")?
                .to_owned();
            ensure!(!resolved.is_empty(), "empty advisory DB path");
            absolute(&mut resolved, root)?;
            *path = PathBuf::from(resolved);
        }
        ensure!(
            !c.security_audit.issue_label.trim().is_empty(),
            "empty audit label"
        );
        for (skills, implementation) in [
            (&c.gstack.review_skills, false),
            (&c.gstack.ci_skills, false),
            (&c.gstack.implementation_skills, true),
        ] {
            let mut known = HashSet::new();
            for skill in skills {
                ensure!(
                    known.insert(skill)
                        && (matches!(
                            skill.as_str(),
                            "review"
                                | "health"
                                | "investigate"
                                | "qa"
                                | "qa-only"
                                | "plan-eng-review"
                                | "plan-design-review"
                                | "plan-devex-review"
                        ) || (implementation && skill == "cso")),
                    "unsupported or duplicate stage {skill}"
                );
            }
        }
        ensure!(!c.repositories.is_empty(), "no repositories");
        let mut names = HashSet::new();
        let mut paths = HashSet::new();
        let mut roots = HashSet::new();
        let mut rsi_scopes = HashSet::new();
        let repo_name = regex::Regex::new(r"^[a-zA-Z0-9_][a-zA-Z0-9_.-]*/[a-zA-Z0-9_.-]+$")?;
        for r in &mut c.repositories {
            if r.repository.is_empty() {
                r.repository = r.github.repository.clone()
            }
            r.github.repository = r.repository.clone();
            absolute(&mut r.github.auth_config_dir, root)?;
            for path in [
                &mut r.path,
                &mut r.worktree_root,
                &mut r.production_path,
                &mut r.production_checkout_path,
            ] {
                absolute(path, &cwd)?
            }
            ensure!(
                repo_name.is_match(&r.repository) && names.insert(r.repository.to_lowercase()),
                "invalid or duplicate repository"
            );
            ensure!(
                !r.path.is_empty()
                    && paths.insert(r.path.clone())
                    && !r.worktree_root.is_empty()
                    && roots.insert(r.worktree_root.clone()),
                "invalid or duplicate checkout/worktree"
            );
            ensure!(
                !r.base_branch.starts_with('-')
                    && !r.base_branch.is_empty()
                    && !r.branch_prefix.starts_with('-'),
                "invalid branch"
            );
            if !r.production_checkout_path.is_empty() {
                ensure!(
                    !r.production_path.is_empty()
                        && !Path::new(&r.production_checkout_path).starts_with(&r.production_path)
                        && !Path::new(&r.production_path).starts_with(&r.production_checkout_path),
                    "overlapping production paths"
                );
            }
            for v in r
                .validation
                .iter()
                .chain(&r.production_commands)
                .chain(&r.health_checks)
            {
                ensure!(
                    !v.name.trim().is_empty()
                        && v.argv.first().is_some_and(|s| !s.is_empty())
                        && v.timeout_seconds > 0,
                    "expected named argv command"
                )
            }
            for p in &r.frozen_paths {
                ensure!(relative(p.trim_end_matches('/')), "invalid frozen path")
            }
            for p in r.frozen_paths.iter().chain(&c.automation.protected_paths) {
                glob::Pattern::new(p)?;
            }
            if let Some(scope) = &mut r.rsi {
                scope.validate()?;
                if let Some(worker) = &mut scope.worker {
                    absolute(&mut worker.engine, root)?;
                    absolute(&mut worker.database, root)?;
                }
                if let Some(signing) = &mut scope.signing {
                    absolute(&mut signing.source_signer, root)?;
                    absolute(&mut signing.receipt_signer, root)?;
                }
                ensure!(
                    rsi_scopes.insert((scope.tenant.clone(), scope.project.clone())),
                    "duplicate PERFITRSI project scope"
                );
                ensure!(
                    w.durable() && w.independent_verifier && w.oracle.enabled
                        && !c.automation.enable_auto_merge,
                    "PERFITRSI requires durable delivery, frozen validation, independent verification and manual merge"
                );
            }
            if w.governed() {
                let names: HashSet<_> = r.validation.iter().map(|v| &v.name).collect();
                ensure!(
                    !names.is_empty()
                        && names.len() == r.validation.len()
                        && (r.score_command.is_empty() || names.contains(&r.score_command)),
                    "unique validation commands required"
                );
            } else {
                ensure!(
                    r.score_command.is_empty() && r.frozen_paths.is_empty(),
                    "governance required"
                )
            }
            ensure!(
                r.production_path.is_empty()
                    || !w.production.verify_after_update
                    || !r.health_checks.is_empty(),
                "health checks required"
            );
        }
        if let Some(t) = &c.telegram {
            ensure!(
                t.allowed_user_ids.iter().all(|id| *id > 0)
                    && (10..=86400).contains(&t.issue_poll_seconds),
                "invalid Telegram user IDs or issue polling interval"
            );
        }
        c.supervisor.validate(&c)?;
        Ok(c)
    }
    pub fn repo(&self, name: Option<&str>) -> Result<&Repo> {
        if let Some(n) = name {
            return self
                .repositories
                .iter()
                .find(|r| r.repository == n)
                .context("repository not configured");
        }
        ensure!(self.repositories.len() == 1, "select --repository");
        Ok(&self.repositories[0])
    }
}
