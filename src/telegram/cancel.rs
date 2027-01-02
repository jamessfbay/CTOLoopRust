//! Explicit local controls. Never infer a target from prose.
use super::*;
use crate::supervisor::{claim_input, private_sender, stop_issue};
use rusqlite::Connection;

fn number(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|n| *n > 0)
}

impl Bot<'_> {
    pub(super) fn register_controls(&self, owner: i64) -> Result<()> {
        let chat = json!({"type":"chat","chat_id":owner});
        // A chat-specific menu shadows inherited commands. Preserve those entries.
        let mut commands = Vec::new();
        for scope in [
            &chat,
            &json!({"type":"all_private_chats"}),
            &json!({"type":"default"}),
        ] {
            let list = self
                .api
                .request("getMyCommands", json!({"scope":scope}), 12)?;
            commands = list.as_array().context("invalid command menu")?.clone();
            if !commands.is_empty() {
                break;
            }
        }
        let mut controls = vec![
            json!({"command":"cancel","description":"取消指定 Issue 和对应的 Worker"}),
            json!({"command":"sessions","description":"查看运行中的 Telegram 和 Issue 主会话"}),
            json!({"command":"close","description":"选择并停止一个正在运行的主会话"}),
        ];
        if self.service.cfg.supervisor.native_codex {
            controls.extend([
                json!({"command":"cli","description":"查看或切换 CLI · status / codex / antigravity / grok / default"}),
                json!({"command":"grok","description":"单次使用 Grok Build 执行任务"}),
                json!({"command":"agy","description":"单次使用 Antigravity 执行任务"}),
                json!({"command":"codex","description":"单次使用 Codex 执行任务"}),
                json!({"command":"models","description":"查看已配置模型和分层调度用法"}),
                json!({"command":"model","description":"设置 Main、项目或 Codex Worker 模型"}),
                json!({"command":"effort","description":"设置 Main、项目或 Codex Worker 推理强度"}),
                json!({"command":"workers","description":"设置项目 Worker 并发上限"}),
            ]);
        }
        if controls.iter().all(|c| commands.contains(c)) {
            return Ok(());
        }
        commands.retain(|item| !controls.iter().any(|c| item["command"] == c["command"]));
        ensure!(
            commands.len() + controls.len() <= 100,
            "Telegram command menu full"
        );
        commands.splice(0..0, controls);
        ensure!(
            self.api.request(
                "setMyCommands",
                json!({"scope":chat,"commands":commands}),
                12
            )? == true,
            "Telegram command registration failed"
        );
        Ok(())
    }

    pub(super) fn cancel_reply(&self, db: &Connection, owner: i64, text: &str) -> Result<i64> {
        db.execute(
            "INSERT INTO mission_notices(bot,owner,message) VALUES(?,?,?)",
            params![self.id, owner, text],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub(super) fn cancel_command(&self, db: &Connection, msg: &V) -> Result<bool> {
        let (cmd, args) = commands::split_word(string(&msg["text"]).trim());
        let (name, target) = cmd.split_once('@').unwrap_or((cmd, &self.username));
        if !matches!(name, "/cancel" | "/sessions" | "/close") {
            return Ok(false);
        }
        let Some((owner, mid)) = private_sender(self.service, msg) else {
            return Ok(true);
        };
        if !target.eq_ignore_ascii_case(&self.username) || !claim_input(db, self.id, owner, mid)? {
            return Ok(true);
        }
        if name != "/cancel" {
            self.session_command(db, owner, name, args)?;
            return Ok(true);
        }
        if !args.is_empty() {
            let text = match number(args) {
                Some(n) => stop_issue(db, self.id, owner, n)?,
                None => "用法：/cancel 或 /cancel #2。一次只能取消一个 Issue。".into(),
            };
            self.cancel_reply(db, owner, &text)?;
            return Ok(true);
        }
        db.execute(
            "DELETE FROM telegram_cancel_choices WHERE expires<=unixepoch()",
            [],
        )?;
        let notice = self.cancel_reply(db,owner,
            "选择要停止的 PERFIT-DEV 任务（5 分钟内有效）。点击即停止该任务和对应 Worker，不回滚改动。也可发送 /cancel #编号。")?;
        let count = db.execute(
            "INSERT INTO telegram_cancel_choices(notice,issue,revision,attempt,state,expires)
             SELECT ?,issue,revision,attempt,state,unixepoch()+300 FROM missions
             WHERE bot=? AND owner=? AND issue IS NOT NULL AND state IN ('running','queued','paused','blocked')
             ORDER BY state='running' DESC, updated DESC LIMIT 20",
            params![notice,self.id,owner])?;
        if count == 0 {
            db.execute(
                "UPDATE mission_notices SET message='当前没有可取消的 Issue。' WHERE id=?",
                [notice],
            )?;
        }
        Ok(true)
    }

    pub(super) fn control_callback(&self, db: &Connection, query: &V) -> Result<&'static str> {
        let Some(owner) = query["from"]["id"].as_i64() else {
            return Ok("无效请求");
        };
        let msg = &query["message"];
        if !self.allowed(owner)
            || !self.settings.allow_issue_writes
            || query["from"]["is_bot"] != false
            || msg["chat"]["type"] != "private"
            || msg["chat"]["id"] != owner
            || msg["from"]["id"] != self.id
        {
            return Ok("无权操作");
        }
        let data = string(&query["data"]);
        if let Some(key) = data.strip_prefix("release:") {
            return self.release_callback(db, owner, msg["message_id"].as_i64(), key);
        }
        if let Some(key) = data.strip_prefix("close:") {
            return self.close_callback(db, owner, msg["message_id"].as_i64(), key);
        }
        if data.starts_with("permit:") {
            let Some(mid) = msg["message_id"].as_i64() else {
                return Ok("无效请求");
            };
            return crate::supervisor::permission::respond(db, self.id, owner, mid, data);
        }
        let Some((notice, issue)) = data
            .strip_prefix("cancel:")
            .and_then(|s| s.split_once(':'))
            .and_then(|(a, b)| Some((number(a)?, number(b)?)))
        else {
            return Ok("无效请求");
        };
        let valid:bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM telegram_cancel_choices c
             JOIN mission_notices n ON n.id=c.notice
             JOIN missions m ON m.bot=n.bot AND m.owner=n.owner AND m.issue=c.issue
             WHERE n.bot=? AND n.owner=? AND n.sent_id=? AND c.notice=? AND c.issue=?
             AND c.expires>unixepoch() AND m.revision=c.revision AND m.attempt=c.attempt AND m.state=c.state)",
            params![self.id,owner,msg["message_id"].as_i64(),notice,issue], |r|r.get(0))?;
        if !valid {
            return Ok("菜单已失效或任务已变化，请重新发送 /cancel");
        }
        let text = stop_issue(db, self.id, owner, issue)?;
        self.cancel_reply(db, owner, &text)?;
        db.execute(
            "DELETE FROM telegram_cancel_choices WHERE notice=?",
            [notice],
        )?;
        Ok("已收到停止请求")
    }
}

pub(super) fn keyboard(db: &Connection, notice: i64) -> Result<Vec<V>> {
    let close = super::sessions::keyboard(db, notice)?;
    if !close.is_empty() {
        return Ok(close);
    }
    let mut stmt = db.prepare(
        "SELECT issue,state FROM telegram_cancel_choices
        WHERE notice=? AND expires>unixepoch() ORDER BY state='running' DESC,issue DESC",
    )?;
    let rows = stmt.query_map([notice], |row| {
        let issue:i64 = row.get(0)?;
        let state:String = row.get(1)?;
        let label = match state.as_str() {
            "running"=>"执行中", "queued"=>"已排队", "paused"=>"已暂停", _=>"受阻",
        };
        Ok(json!([{"text":format!("取消 #{issue} · {label}"), "callback_data":format!("cancel:{notice}:{issue}")}]))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
