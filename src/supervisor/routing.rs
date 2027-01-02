//! Resolve private preferences before queueing. Issue jobs only use repository configuration.
use super::*;
use crate::config::Repo;
use rusqlite::Connection;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Settings {
    pub model: String,
    pub effort: String,
}

impl Settings {
    fn overlay(&mut self, model: &str, effort: &str) {
        if !model.is_empty() {
            self.model = model.into();
        }
        if !effort.is_empty() {
            self.effort = effort.into();
        }
    }
    fn describe(&self) -> String {
        let model = if self.model.is_empty() {
            "CLI 默认"
        } else {
            &self.model
        };
        if self.effort.is_empty() {
            model.into()
        } else {
            format!("{model} / {}", self.effort)
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Route {
    pub provider: Provider,
    pub session: Settings,
    pub worker: Settings,
    pub workers: usize,
}

impl Route {
    pub(crate) fn describe(&self) -> String {
        let mut line = self.session.describe();
        if self.workers > 0 {
            let worker = if self.provider == Provider::Codex {
                format!("{} · 上限 {}", self.worker.describe(), self.workers)
            } else {
                format!("由 CLI 管理 · 建议上限 {}", self.workers)
            };
            line.push_str(&format!(" · Worker {worker}"));
        }
        line
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Plan {
    pub main: Route,
    pub projects: BTreeMap<String, Route>,
}

#[derive(Default, Serialize, Deserialize)]
struct Preferences {
    providers: BTreeMap<String, Provider>,
    workers: BTreeMap<String, usize>,
    // Keep each CLI's overrides separate when temporarily switching providers.
    settings: BTreeMap<String, Settings>,
}

fn defaults(cfg: &Config, p: Provider) -> (&str, &str) {
    match p {
        Provider::Codex => (&cfg.codex.model, &cfg.codex.reasoning_effort),
        Provider::Grok => (&cfg.grok.model, &cfg.grok.reasoning_effort),
        Provider::Antigravity => (&cfg.antigravity.model, &cfg.antigravity.reasoning_effort),
    }
}

fn valid_model(id: &str) -> bool {
    id.len() <= 128
        && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_./:+@".contains(&c))
}

fn efforts(p: Provider) -> &'static [&'static str] {
    match p {
        Provider::Codex => &[
            "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
        ],
        Provider::Grok => &["low", "medium", "high", "xhigh"],
        Provider::Antigravity => &["none", "low", "medium", "high", "xhigh", "max"],
    }
}

pub(super) fn validate(cfg: &Config) -> Result<()> {
    let check = |p, model: &str, effort: &str| -> Result<()> {
        ensure!(
            model.is_empty() || valid_model(model),
            "invalid {} model ID",
            Provider::label(p)
        );
        ensure!(
            effort.is_empty() || efforts(p).contains(&effort),
            "unsupported {} reasoning_effort",
            p.label()
        );
        Ok(())
    };
    for p in [Provider::Codex, Provider::Grok, Provider::Antigravity] {
        let (model, effort) = defaults(cfg, p);
        check(p, model, effort)?;
    }
    check(
        cfg.agent.provider,
        &cfg.agent.model,
        &cfg.agent.reasoning_effort,
    )?;
    for r in &cfg.repositories {
        let p = r.provider.unwrap_or(cfg.agent.provider);
        check(p, &r.model, &r.reasoning_effort)?;
        ensure!(
            p == Provider::Codex
                || (r.worker_model.is_empty() && r.worker_reasoning_effort.is_empty()),
            "{} worker model and effort require Codex",
            r.repository
        );
        check(p, &r.worker_model, &r.worker_reasoning_effort)?;
        ensure!(
            r.max_workers
                .is_none_or(|n| (1..=cfg.supervisor.max_workers_per_project).contains(&n)),
            "{} invalid max_workers",
            r.repository
        );
    }
    Ok(())
}

fn key(role: &str, repo: &str, p: Provider) -> String {
    format!("{role}|{repo}|{}", p.key())
}

impl Preferences {
    fn load(db: &Connection, bot: i64, owner: i64) -> Result<Self> {
        let data: Option<String> = db
            .query_row(
                "SELECT preferences FROM supervisor_routing WHERE bot=? AND owner=?",
                params![bot, owner],
                |r| r.get(0),
            )
            .optional()?;
        Ok(data
            .map(|s| serde_json::from_str(&s))
            .transpose()?
            .unwrap_or_default())
    }

    fn resolve(&self, cfg: &Config, main: Provider) -> Plan {
        let route = |repo: Option<&Repo>| {
            let name = repo.map_or("", |r| r.repository.as_str());
            let provider = self
                .providers
                .get(name)
                .copied()
                .or_else(|| repo.and_then(|r| r.provider))
                .unwrap_or(main);
            let (model, effort) = defaults(cfg, provider);
            let mut session = Settings {
                model: model.into(),
                effort: effort.into(),
            };
            let mut worker = Settings::default();
            let mut workers = 0;
            if let Some(r) = repo {
                let cap = r
                    .max_workers
                    .unwrap_or(cfg.supervisor.max_workers_per_project);
                workers = self.workers.get(name).copied().unwrap_or(cap).min(cap);
                if provider == r.provider.unwrap_or(cfg.agent.provider) {
                    session.overlay(&r.model, &r.reasoning_effort);
                    worker.overlay(&r.worker_model, &r.worker_reasoning_effort);
                }
                if let Some(v) = self.settings.get(&key("worker", name, provider)) {
                    worker.overlay(&v.model, &v.effort);
                }
            } else if provider == cfg.agent.provider {
                session.overlay(&cfg.agent.model, &cfg.agent.reasoning_effort);
            }
            let role = if repo.is_some() { "project" } else { "main" };
            if let Some(v) = self.settings.get(&key(role, name, provider)) {
                session.overlay(&v.model, &v.effort);
            }
            Route {
                provider,
                session,
                worker,
                workers,
            }
        };
        Plan {
            main: route(None),
            projects: cfg
                .repositories
                .iter()
                .map(|r| (r.repository.clone(), route(Some(r))))
                .collect(),
        }
    }
}

impl Plan {
    pub(super) fn configured(cfg: &Config, main: Provider) -> Self {
        Preferences::default().resolve(cfg, main)
    }
    pub(super) fn telegram(
        cfg: &Config,
        db: &Connection,
        bot: i64,
        owner: i64,
        main: Provider,
    ) -> Result<Self> {
        Ok(Preferences::load(db, bot, owner)?.resolve(cfg, main))
    }

    pub(super) fn restrict(&mut self, cfg: &Config, provider: Provider) -> Result<()> {
        ensure!(
            self.main.provider == provider,
            "queued Main provider mismatch"
        );
        // A later policy reduction takes effect even for queued work.
        for repo in &cfg.repositories {
            if let Some(route) = self.projects.get_mut(&repo.repository) {
                route.workers = route.workers.min(
                    repo.max_workers
                        .unwrap_or(cfg.supervisor.max_workers_per_project),
                );
            }
        }
        Ok(())
    }

    fn status(&self, cfg: &Config) -> String {
        let issue = Self::configured(cfg, cfg.agent.provider);
        let mut lines = vec![
            format!(
                "Telegram Main · {} · {}",
                self.main.provider.label(),
                self.main.describe()
            ),
            format!(
                "Issue Main · {} · {}",
                issue.main.provider.label(),
                issue.main.describe()
            ),
        ];
        for (name, r) in &self.projects {
            lines.push(format!(
                "{name} · {} · {}",
                r.provider.label(),
                r.describe()
            ));
        }
        lines.push("项目设置仅针对 Telegram。单次使用 /agy、/grok 或 /codex 加任务。".into());
        lines.join("\n")
    }
}

fn repo_for<'a>(cfg: &'a Config, name: &str) -> Option<&'a Repo> {
    let mut found = cfg.repositories.iter().filter(|r| {
        r.repository.eq_ignore_ascii_case(name)
            || r.repository
                .rsplit('/')
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
    });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

const USAGE:&str="用法 /cli main <CLI> 或 /cli project <项目> <CLI>，CLI 可选 codex、antigravity、grok。\n/model main <模型> · /effort main <强度>\n/model project|worker <项目> <模型>\n/effort project|worker <项目> <强度>\n/workers <项目> <并发上限>\n用 default 恢复对应配置。/cli status 查看当前设置。";

pub(super) fn control(
    s: &Service,
    db: &Connection,
    bot: i64,
    owner: i64,
    cmd: &str,
    args: &str,
) -> Result<String> {
    let cfg = &s.cfg;
    let main = chat::selected(s, db, bot, owner)?;
    let mut prefs = Preferences::load(db, bot, owner)?;
    let current = prefs.resolve(cfg, main);
    let words = args.split_whitespace().collect::<Vec<_>>();
    let (role, name, value) = match (cmd, words.as_slice()) {
        ("/cli", [] | ["status"]) => return Ok(current.status(cfg)),
        ("/models", []) => {
            let mut lines = vec!["已配置的模型和强度，实际可用性取决于 CLI 账号。".to_owned()];
            let configured = Plan::configured(cfg, cfg.agent.provider);
            for p in [Provider::Codex, Provider::Antigravity, Provider::Grok] {
                let (model, _) = defaults(cfg, p);
                let mut ids = std::collections::BTreeSet::from([model]);
                for plan in [&current, &configured] {
                    for r in std::iter::once(&plan.main)
                        .chain(plan.projects.values())
                        .filter(|r| r.provider == p)
                    {
                        ids.extend([r.session.model.as_str(), r.worker.model.as_str()]);
                    }
                }
                ids.remove("");
                let list = if ids.is_empty() {
                    "CLI 默认".into()
                } else {
                    ids.into_iter().collect::<Vec<_>>().join(", ")
                };
                lines.push(format!("{} · {list} · {}", p.label(), efforts(p).join("/")));
            }
            lines.push(USAGE.into());
            return Ok(lines.join("\n"));
        }
        ("/cli", [v]) | ("/cli" | "/model" | "/effort", ["main", v]) => ("main", "", *v),
        ("/workers", [n, v]) => ("project", *n, *v),
        ("/cli" | "/model" | "/effort", ["project", n, v]) => ("project", *n, *v),
        ("/model" | "/effort", ["worker", n, v]) => ("worker", *n, *v),
        ("/cli", ["worker", ..]) => {
            return Ok("Worker 由项目 CLI 原生创建。请使用 /cli project <项目> <CLI>。".into())
        }
        _ => return Ok(USAGE.into()),
    };
    let reset = value == "default";
    let (name, p, cap) = if role == "main" {
        ("", main, 0)
    } else {
        let Some(repo) = repo_for(cfg, name) else {
            return Ok("项目不存在或简称重复，请填写完整的 owner/repo。".into());
        };
        let name = repo.repository.as_str();
        (
            name,
            current.projects[name].provider,
            repo.max_workers
                .unwrap_or(cfg.supervisor.max_workers_per_project),
        )
    };
    if cmd == "/cli" {
        let choice = Provider::parse(value);
        if !reset && choice.is_none() {
            return Ok(USAGE.into());
        }
        if role == "main" {
            if let Some(choice) = choice {
                db.execute(
                    "INSERT INTO supervisor_cli_preferences(bot,owner,provider) VALUES(?,?,?)
                    ON CONFLICT(bot,owner) DO UPDATE SET provider=excluded.provider",
                    params![bot, owner, choice.key()],
                )?;
            } else {
                db.execute(
                    "DELETE FROM supervisor_cli_preferences WHERE bot=? AND owner=?",
                    params![bot, owner],
                )?;
            }
            return Ok(prefs
                .resolve(cfg, choice.unwrap_or(cfg.agent.provider))
                .status(cfg));
        }
        if let Some(choice) = choice {
            prefs.providers.insert(name.into(), choice);
        } else {
            prefs.providers.remove(name);
        }
    } else if cmd == "/workers" {
        if reset {
            prefs.workers.remove(name);
        } else {
            let Some(n) = value
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=cap).contains(n))
            else {
                return Ok(format!("该项目 Worker 并发上限可设为 1–{cap}。"));
            };
            prefs.workers.insert(name.into(), n);
        }
    } else {
        if role == "worker" && p != Provider::Codex {
            return Ok(format!(
                "{} 的 Worker 模型和强度由 CLI 管理，未更改。",
                p.label()
            ));
        }
        let k = key(role, name, p);
        let settings = prefs.settings.entry(k.clone()).or_default();
        let value = if reset { "" } else { value };
        if cmd == "/model" {
            if !reset && (!valid_model(value) || super::control::redact(value) != value) {
                return Ok("无效模型 ID，请使用 /models 查看配置。".into());
            }
            settings.model = value.into();
        } else {
            if !reset && !efforts(p).contains(&value) {
                return Ok(format!(
                    "{} 支持的配置值为 {}。",
                    p.label(),
                    efforts(p).join("、")
                ));
            }
            settings.effort = value.into();
        }
        if settings.model.is_empty() && settings.effort.is_empty() {
            prefs.settings.remove(&k);
        }
    }
    db.execute(
        "INSERT INTO supervisor_routing(bot,owner,preferences) VALUES(?,?,?)
        ON CONFLICT(bot,owner) DO UPDATE SET preferences=excluded.preferences",
        params![bot, owner, serde_json::to_string(&prefs)?],
    )?;
    let next = prefs.resolve(cfg, main);
    let r = if role == "main" {
        &next.main
    } else {
        &next.projects[name]
    };
    let label = if role == "main" { "Main" } else { name };
    Ok(format!(
        "Telegram {label} · {} · {}\n对新任务生效。",
        r.provider.label(),
        r.describe()
    ))
}
