mod activity;
mod cancel;
mod commands;
mod progress;
mod release;
mod sessions;
mod uploads;

use crate::{
    config::Telegram,
    github::string,
    process::{clip, run as run_command},
    service::{Service, STOP},
};
use anyhow::{ensure, Context, Result};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value as V};
use std::{
    fmt,
    fs::OpenOptions,
    io::Write,
    process::Command,
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

pub const TOKEN_ENV: &str = "CTOLOOP_TELEGRAM_BOT_TOKEN";

#[derive(Debug)]
struct ApiError {
    method: &'static str,
    code: i64,
    retry_after: Option<i64>,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Telegram {} failed (API code {})",
            self.method, self.code
        )
    }
}

impl std::error::Error for ApiError {}

struct Api {
    token: String,
}

impl Api {
    fn request(&self, method: &'static str, payload: V, timeout: u64) -> Result<V> {
        let mut body = tempfile::NamedTempFile::new()?;
        serde_json::to_writer(body.as_file_mut(), &payload)?;
        body.as_file_mut().flush()?;
        // Pass the token through stdin, away from process arguments and diagnostics.
        let config = format!(
            "url = \"https://api.telegram.org/bot{}/{method}\"\n",
            self.token
        );
        let output = run_command(
            Command::new("curl")
                .args([
                    "-q",
                    "--silent",
                    "--proto",
                    "=https",
                    "--connect-timeout",
                    "5",
                    "--config",
                    "-",
                    "--header",
                    "Content-Type: application/json",
                    "--data-binary",
                ])
                .arg(format!("@{}", body.path().display()))
                .env_remove(TOKEN_ENV)
                .env_remove("CTOLOOP_CONTROL_GITHUB_TOKEN"),
            &config,
            timeout,
        )?;
        ensure!(
            output.code == 0,
            "Telegram {method} transport failed ({})",
            output.code
        );
        let response: V = serde_json::from_str(&output.text)
            .map_err(|_| anyhow::anyhow!("Telegram {method} returned invalid JSON"))?;
        if response["ok"] != true {
            if method == "deleteMessage"
                && response["error_code"] == 400
                && response["description"] == "Bad Request: message to delete not found"
            {
                return Ok(json!(true));
            }
            return Err(ApiError {
                method,
                code: response["error_code"].as_i64().unwrap_or_default(),
                retry_after: response["parameters"]["retry_after"].as_i64(),
            }
            .into());
        }
        Ok(response["result"].clone())
    }
}

struct Bot<'a> {
    api: Api,
    id: i64,
    username: String,
    service: &'a Service,
    settings: &'a Telegram,
}

impl Bot<'_> {
    fn allowed(&self, id: i64) -> bool {
        self.settings.allowed_user_ids.contains(&id)
    }

    fn send(&self, chat: i64, message: &str) -> Result<()> {
        self.send_id(chat, message, vec![]).map(|_| ())
    }

    fn send_id(&self, chat: i64, message: &str, buttons: Vec<V>) -> Result<Option<i64>> {
        // Telegram also accepts astral Unicode. Count UTF-16 units conservatively.
        let mut remaining = 4000;
        let text: String = message
            .chars()
            .take_while(|c| {
                let units = c.len_utf16();
                if units > remaining {
                    return false;
                }
                remaining -= units;
                true
            })
            .collect();
        let mut payload =
            json!({"chat_id":chat, "text":text, "link_preview_options":{"is_disabled":true}});
        if !buttons.is_empty() {
            payload["reply_markup"] = json!({"inline_keyboard":buttons});
        }
        let result = self.api.request("sendMessage", payload, 12)?;
        Ok(result["message_id"].as_i64())
    }

    fn deliver_missions(&self) -> Result<()> {
        if !self.service.cfg.supervisor.enabled {
            return Ok(());
        }
        let mut db = self.service.db.conn()?;
        self.retire_release_prompts(&mut db)?;
        // Do not let a later status overtake a rate-limited message in the
        // same chat. Hidden legacy notices must not stall direct mode.
        let mut stmt = db.prepare(
            "SELECT id,owner,message FROM mission_notices AS n
            WHERE bot=?1 AND sent_id IS NULL AND retry_at<=?2
              AND (NOT ?3 OR mission IS NULL)
              AND NOT EXISTS (SELECT 1 FROM mission_notices AS earlier
                WHERE earlier.bot=n.bot AND earlier.owner=n.owner AND earlier.id<n.id
                  AND earlier.sent_id IS NULL AND earlier.retry_at>?2
                  AND (NOT ?3 OR earlier.mission IS NULL))
            ORDER BY id LIMIT 30",
        )?;
        let messages = stmt
            .query_map(
                params![
                    self.id,
                    Utc::now().timestamp(),
                    self.service.cfg.supervisor.direct_master
                ],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, owner, text) in messages {
            if !self.allowed(owner) {
                continue;
            }
            let buttons = if let Some(row) = release::buttons(&db, id)? {
                if !self.service.cfg.supervisor.publish.enabled {
                    continue;
                }
                vec![row]
            } else {
                match crate::supervisor::permission::buttons(&db, id)? {
                    Some(row) => vec![row],
                    None => cancel::keyboard(&db, id)?,
                }
            };
            match self.send_id(owner, &text, buttons) {
                Ok(sent) => {
                    db.execute(
                        "UPDATE mission_notices SET sent_id=? WHERE id=?",
                        params![sent.context("missing Telegram message id")?, id],
                    )?;
                }
                Err(error) => {
                    let wait = error
                        .downcast_ref::<ApiError>()
                        .and_then(|e| e.retry_after)
                        .unwrap_or(30);
                    db.execute(
                        "UPDATE mission_notices SET retry_at=? WHERE id=?",
                        params![Utc::now().timestamp() + wait.clamp(1, 3600), id],
                    )?;
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    fn receive(&self, timeout: u64) -> Result<()> {
        let mut db = self.service.db.conn()?;
        // Telegram can choose a new update ID sequence after a week without updates.
        let mut offset: Option<i64> = db
            .query_row(
                "SELECT next_offset FROM telegram_input WHERE bot_id=? AND received_at>=?",
                params![self.id, Utc::now().timestamp() - 6 * 86400],
                |row| row.get(0),
            )
            .optional()?;
        let mut params = json!({"timeout":timeout, "allowed_updates":["message"], "limit":50});
        if self.service.cfg.supervisor.enabled {
            params["allowed_updates"] = json!(["message", "callback_query"]);
        }
        if let Some(id) = offset {
            params["offset"] = json!(id);
        }
        let response = self.api.request("getUpdates", params, timeout + 10)?;
        let mut updates = response
            .as_array()
            .context("invalid Telegram updates")?
            .clone();
        updates.sort_by_key(|v| v["update_id"].as_i64());
        for update in updates {
            if STOP.load(Ordering::Relaxed) {
                break;
            }
            let next = update["update_id"]
                .as_i64()
                .and_then(|n| n.checked_add(1))
                .context("invalid Telegram update ID")?;
            if offset.is_some_and(|current| next <= current) {
                continue;
            }
            // Do not hold a SQLite write lock during the Telegram download.
            let attachment = self.attachment(&db, &update["message"])?;
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let plain = self.service.cfg.supervisor.enabled
                && (self.service.cfg.supervisor.direct_master
                    || string(&update["message"]["text"]).trim() != "/id");
            let callback = &update["callback_query"];
            let mut answer = None;
            if plain && !callback.is_null() {
                answer = Some(self.control_callback(&tx, callback)?);
            } else if let Some(upload) = attachment {
                crate::supervisor::ingest_attachment(
                    self.service,
                    &tx,
                    self.id,
                    &update["message"],
                    upload,
                )?;
            } else if plain && !self.cancel_command(&tx, &update["message"])? {
                let mut message = &update["message"];
                let mut addressed;
                let (cmd, args) = commands::split_word(string(&message["text"]).trim());
                let mut for_us = true;
                if let Some((name, target)) = cmd.split_once('@') {
                    if self.service.cfg.supervisor.native_codex
                        && matches!(
                            name,
                            "/cli"
                                | "/model"
                                | "/models"
                                | "/effort"
                                | "/workers"
                                | "/grok"
                                | "/agy"
                                | "/antigravity"
                                | "/codex"
                                | "/confirm"
                        )
                    {
                        for_us = target.eq_ignore_ascii_case(&self.username);
                        addressed = message.clone();
                        addressed["text"] = json!(format!("{name} {args}"));
                        message = &addressed;
                    }
                }
                if for_us {
                    crate::supervisor::ingest(self.service, &tx, self.id, message)?;
                }
            }
            tx.execute(
                "INSERT INTO telegram_input(bot_id, next_offset, received_at)
                 VALUES(?1, ?2, ?3) ON CONFLICT(bot_id) DO UPDATE
                 SET next_offset=excluded.next_offset, received_at=excluded.received_at",
                params![self.id, next, Utc::now().timestamp()],
            )?;
            tx.commit()?;
            offset = Some(next);
            if let Some(text) = answer {
                if let Err(error) = self.api.request(
                    "answerCallbackQuery",
                    json!({"callback_query_id":callback["id"],"text":text}),
                    5,
                ) {
                    eprintln!("Telegram button acknowledgement: {error}");
                }
            }
            if plain {
                continue;
            }
            if let Err(error) = self.reply(&update["message"]) {
                eprintln!("telegram reply: {error}");
            }
        }
        Ok(())
    }

    fn reply(&self, message: &V) -> Result<()> {
        let Some(sender) = message["from"]["id"].as_i64() else {
            return Ok(());
        };
        if sender <= 0 || message["chat"]["type"] != "private" || message["chat"]["id"] != sender {
            return Ok(());
        }
        let text = string(&message["text"]).trim();
        let (command, args) = commands::split_word(text);
        let command = if let Some((command, target)) = command.split_once('@') {
            if !target.eq_ignore_ascii_case(&self.username) {
                return Ok(());
            }
            command
        } else {
            command
        };
        if command == "/id" {
            return self.send(sender, &format!("Telegram ID {sender}"));
        }
        if !command.starts_with('/') || !self.allowed(sender) {
            return Ok(());
        }
        let reply = self
            .command(sender, command, args)
            .unwrap_or_else(|e| clip(&e.to_string(), 500));
        self.send(sender, &reply)
    }
}

pub fn run(service: &Service, once: bool) -> Result<()> {
    let settings = service
        .cfg
        .telegram
        .as_ref()
        .context("missing [telegram] configuration")?;
    let token = std::env::var(TOKEN_ENV).context("CTOLOOP_TELEGRAM_BOT_TOKEN is unset")?;
    let (bot_id, key) = token
        .split_once(':')
        .context("invalid Telegram bot token format")?;
    let bot_id: i64 = bot_id
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid Telegram bot ID"))?;
    ensure!(
        bot_id > 0
            && !key.is_empty()
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
        "invalid Telegram bot token format"
    );
    let api = Api { token };
    let identity = api.request("getMe", json!({}), 12)?;
    let username = string(&identity["username"]).to_owned();
    ensure!(
        identity["id"] == bot_id && !username.is_empty(),
        "invalid Telegram bot identity"
    );
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(
            service
                .db
                .path
                .with_file_name(format!("telegram-{bot_id}.lock")),
        )?;
    lock.try_lock()
        .context("Telegram bot is already running for this state directory")?;
    service
        .db
        .conn()?
        .execute_batch(include_str!("schema.sql"))?;
    let bot = Bot {
        api,
        id: bot_id,
        username,
        service,
        settings,
    };
    if service.cfg.supervisor.enabled {
        crate::supervisor::init(service)?;
        service.db.conn()?.execute(
            "INSERT INTO supervisor_gateway(singleton,bot) VALUES(1,?)
            ON CONFLICT(singleton) DO UPDATE SET bot=excluded.bot",
            [bot_id],
        )?;
        eprintln!(
            "Telegram @{} verified; private allowlist: {} user(s).",
            bot.username,
            settings.allowed_user_ids.len()
        );
        for &owner in &settings.allowed_user_ids {
            match bot.register_controls(owner) {
                Ok(()) => eprintln!("Telegram /cancel /sessions /close menu ready"),
                Err(error) => eprintln!("Telegram control menu unavailable: {error}"),
            }
        }
    }
    if once {
        bot.receive(0)?;
        bot.deliver_missions()?;
        if service.cfg.supervisor.enabled {
            bot.deliver_progress()?;
            return Ok(());
        }
        bot.poll_activity()?;
        return bot.deliver_activity();
    }
    let interval = Duration::from_secs(settings.issue_poll_seconds);
    let mut checked = None::<Instant>;
    while !STOP.load(Ordering::Relaxed) {
        if let Err(error) = bot.receive(if service.cfg.supervisor.enabled {
            3
        } else {
            15
        }) {
            eprintln!("telegram input: {error}");
            let wait = error
                .downcast_ref::<ApiError>()
                .and_then(|e| e.retry_after)
                .unwrap_or(2);
            for _ in 0..wait.clamp(1, 900) {
                if STOP.load(Ordering::Relaxed) {
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
        }
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        if let Err(error) = bot.deliver_missions() {
            eprintln!("telegram mission notifications: {error}");
        }
        if service.cfg.supervisor.enabled {
            if let Err(error) = bot.deliver_progress() {
                eprintln!("telegram temporary status: {error}");
            }
            continue;
        }
        if checked.is_none_or(|t| t.elapsed() >= interval) {
            checked = Some(Instant::now());
            if let Err(error) = bot.poll_activity() {
                eprintln!("telegram issue polling: {error}");
            }
        }
        if let Err(error) = bot.deliver_activity() {
            eprintln!("telegram notifications: {error}");
        }
    }
    Ok(())
}
