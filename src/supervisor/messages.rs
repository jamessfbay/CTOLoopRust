use super::{
    intent::{route, Intent},
    *,
};
use rusqlite::{Connection, OptionalExtension};

const HELP: &str = "普通消息只进私人对话。\n/issue 优化测试，迭代三轮  创建 PERFIT-DEV Issue，由独立 Master 执行\n/issues  查看最近任务\n/issue #128  查看进度\n/issue #128 继续、暂停、停止或再跑两轮（每次一个操作）";
pub(super) const ISSUE_REQUEST: &str = "tg-issue-";

pub(super) fn notice(s: &Service, db: &Connection, mission: i64, message: &str) -> Result<()> {
    // Direct mode uses the deduplicated Issue feed instead of legacy reports.
    if s.cfg.supervisor.issue_notifications() {
        return Ok(());
    }
    db.execute(
        "INSERT INTO mission_notices(bot,owner,mission,message)
        SELECT bot,owner,id,? FROM missions WHERE id=?",
        params![message, mission],
    )?;
    Ok(())
}

fn reply(db: &Connection, bot: i64, owner: i64, mission: Option<i64>, message: &str) -> Result<()> {
    db.execute(
        "INSERT INTO mission_notices(bot,owner,mission,message) VALUES(?,?,?,?)",
        params![bot, owner, mission, message],
    )?;
    Ok(())
}

pub(crate) fn private_sender(s: &Service, message: &serde_json::Value) -> Option<(i64, i64)> {
    let owner = message["from"]["id"].as_i64()?;
    let mid = message["message_id"].as_i64()?;
    if !s.cfg.supervisor.enabled
        || !authorized(s, owner)
        || message["chat"]["type"] != "private"
        || message["chat"]["id"] != owner
        || message["from"]["is_bot"] == true
        || message.get("forward_origin").is_some()
        || message.get("forward_from").is_some()
    {
        return None;
    }
    Some((owner, mid))
}

pub(crate) fn claim_input(db: &Connection, bot: i64, owner: i64, mid: i64) -> Result<bool> {
    Ok(db.execute(
        "INSERT OR IGNORE INTO mission_input VALUES(?,?,?)",
        params![bot, owner, mid],
    )? == 1)
}

pub(crate) fn ingest_attachment(
    s: &Service,
    db: &Connection,
    bot: i64,
    message: &serde_json::Value,
    upload: Result<(String, Option<String>), &'static str>,
) -> Result<()> {
    let Some((owner, mid)) = private_sender(s, message) else {
        return Ok(());
    };
    if !s.cfg.supervisor.direct_master || !claim_input(db, bot, owner, mid)? {
        return Ok(());
    }
    let (prompt, image) = match upload {
        Ok(data) => data,
        Err(reason) => return reply(db, bot, owner, None, reason),
    };
    let provider = chat::selected(s, db, bot, owner)?;
    if provider != Provider::Codex {
        return reply(
            db,
            bot,
            owner,
            None,
            "当前 CLI 暂不接收附件。请用 /cli codex 切换后重新发送。",
        );
    }
    chat::enqueue(s, db, bot, owner, &prompt, provider)?;
    if let Some(path) = image {
        db.execute(
            "INSERT INTO supervisor_images(question_id,path) VALUES(?,?)",
            params![db.last_insert_rowid(), path],
        )?;
    }
    Ok(())
}

/// Called in the same transaction as the Telegram polling cursor.
pub fn ingest(s: &Service, db: &Connection, bot: i64, message: &serde_json::Value) -> Result<()> {
    let Some((owner, mid)) = private_sender(s, message) else {
        return Ok(());
    };
    let text = message["text"].as_str().unwrap_or("");
    if text.trim().is_empty() || !claim_input(db, bot, owner, mid)? {
        return Ok(());
    }
    // The Telegram poller handles session controls before dispatching regular chat.
    if s.cfg.supervisor.direct_master {
        let mut provider = chat::selected(s, db, bot, owner)?;
        let mut task = text;
        if s.cfg.supervisor.native_codex {
            let (cmd, arg) = text
                .trim()
                .split_once(char::is_whitespace)
                .unwrap_or((text.trim(), ""));
            let arg = arg.trim();
            let respond = |msg: &str| reply(db, bot, owner, None, msg);
            if matches!(cmd, "/cli" | "/model" | "/models" | "/effort" | "/workers") {
                return respond(&routing::control(s, db, bot, owner, cmd, arg)?);
            }
            if let Some(choice) = cmd.strip_prefix('/').and_then(Provider::parse) {
                if arg.is_empty() {
                    return respond("请在 /agy、/grok 或 /codex 后填写任务。");
                }
                task = arg;
                provider = choice;
            }
        }
        if provider != Provider::Codex
            && matches!(
                task.split_whitespace().next(),
                Some("/confirm" | "确认发布")
            )
        {
            return reply(
                db,
                bot,
                owner,
                None,
                "发布确认只能由 Codex Main 处理。请使用原预览中的确认按钮或 /codex 命令。",
            );
        }
        return chat::enqueue(s, db, bot, owner, task, provider);
    }
    let text = text.trim();
    let respond = |m: Option<i64>, body: &str| reply(db, bot, owner, m, body);
    if text == "/start"
        || matches!(
            text.to_ascii_lowercase()
                .trim_end_matches(['!', '！', '.', '。']),
            "hello" | "hi" | "你好" | "您好"
        )
    {
        return respond(None,&format!("你好！已通过 Telegram 用户验证。当前接入 {} 个项目。默认直接对话，不会自动创建 Issue。",s.cfg.repositories.len()));
    }
    if text == "/help" {
        return respond(None, HELP);
    }
    let Ok((issue, action)) = route(text) else {
        return respond(
            None,
            "新建请发送「/issue 具体目标」，轮数为 1 到 20。操作已有任务请使用「/issue #128 继续」。",
        );
    };
    let create = |goal: &str, rounds: u32, number: Option<i64>, state: &str| -> Result<i64> {
        ensure!((1..=20).contains(&rounds), "invalid round count");
        let prefix = if number.is_some() {
            "tg-"
        } else {
            ISSUE_REQUEST
        };
        let key = format!(
            "{prefix}{}",
            crate::process::hash(format!("{bot}:{owner}:{mid}"))
        );
        db.execute("INSERT INTO missions(bot,owner,issue,goal,state,target,updated,creation_key) VALUES(?,?,?,?,?,?,?,?)",
            params![bot,owner,number,goal,state,rounds,now(),key])?;
        Ok(db.last_insert_rowid())
    };
    match &action {
        Intent::Chat => return super::chat::enqueue(s, db, bot, owner, text, Provider::Codex),
        Intent::Help => return respond(None, HELP),
        Intent::List => {
            let mut stmt = db.prepare(
                "SELECT id,issue,state,round,target,goal FROM missions
                 WHERE bot=? AND owner=? ORDER BY updated DESC,id DESC LIMIT 10",
            )?;
            let rows = stmt
                .query_map(params![bot, owner], |r| {
                    let n = r.get::<_, Option<i64>>(1)?;
                    let id = r.get::<_, i64>(0)?;
                    let tag = n.map_or_else(|| format!("任务 {id}"), |v| format!("#{v}"));
                    Ok(format!(
                        "{tag} · {} · {}/{} 轮 · {}",
                        r.get::<_, String>(2)?,
                        r.get::<_, u32>(3)?,
                        r.get::<_, u32>(4)?,
                        clip(
                            &control::redact(&r.get::<_, String>(5)?).replace(['\n', '\r'], " "),
                            80
                        )
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            return if rows.is_empty() {
                respond(None, "暂无任务。发送「/issue 具体目标」创建并执行。")
            } else {
                respond(None, &rows.join("\n"))
            };
        }
        Intent::Denied => {
            return respond(
                None,
                "此入口仅允许本地开发和验证，不能授权发布、合并或更改权限。",
            )
        }
        Intent::CreateIssue { goal, rounds } => {
            let id = create(goal, *rounds, None, "queued")?;
            return respond(
                Some(id),
                &format!("任务 {id} 已排队，计划 {rounds} 轮。建立 PERFIT-DEV Issue 后由独立 Master 执行。"),
            );
        }
        Intent::StopAll => {
            let n = db.execute(
                "UPDATE missions SET state='stopped',revision=revision+1,updated=?
                WHERE bot=? AND owner=? AND state NOT IN ('stopped','done')",
                params![now(), bot, owner],
            )?;
            return respond(None, &format!("已请求停止你的 {n} 个任务。"));
        }
        _ => (),
    }
    // Neither a Telegram reply nor the latest active task selects an issue.
    let Some(n) = issue else {
        return respond(None, HELP);
    };
    let row = db
        .query_row(
            "SELECT id,state,round,target,last FROM missions WHERE bot=? AND owner=? AND issue=?",
            params![bot, owner, n],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, u32>(2)?,
                    r.get::<_, u32>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?;
    let (id, state, round, target, last) = if let Some(row) = row {
        row
    } else {
        if !matches!(
            action,
            Intent::Continue(_) | Intent::Bind(_) | Intent::Resume
        ) || db.query_row(
            "SELECT EXISTS(SELECT 1 FROM missions WHERE issue=?)",
            [n],
            |r| r.get::<_, bool>(0),
        )? {
            return respond(
                None,
                "未找到可操作的任务。首次接管请发送「/issue #编号 继续」。",
            );
        }
        if let Intent::Bind(ref uuid) = action {
            if s.cfg.supervisor.master_bindings.get(&n.to_string()) != Some(uuid) {
                return respond(None, "必须先在本地配置中授权该 Issue 对应的会话。");
            }
        }
        let id = create(
            "Work on the linked issue within local project scope.",
            1,
            Some(n),
            "paused",
        )?;
        (id, "paused".into(), 0, 1, String::new())
    };
    let tag = format!("PERFIT-DEV #{n} · {state} · {round}/{target} 轮");
    let say = |body: &str| respond(Some(id), &format!("{tag}\n{body}"));
    match action {
        Intent::Status | Intent::Handoff => {
            let active:Option<String>=db.query_row("SELECT group_concat(role, ', ') FROM mission_turns WHERE mission=? AND state='running'",[id],|r|r.get(0))?;
            say(&format!("{}\n{}", active.unwrap_or_default(), last))
        }
        Intent::Compare => {
            let mut q = db.prepare(
                "SELECT report FROM mission_rounds WHERE mission=? ORDER BY attempt DESC LIMIT 2",
            )?;
            let reports = q
                .query_map([id], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            say(&reports
                .iter()
                .map(|s| clip(s, 800))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        _ if state == "stopped" => say("任务已停止，请创建新任务。"),
        Intent::Pause | Intent::Stop => {
            let next = if action == Intent::Stop {
                "stopped"
            } else {
                "paused"
            };
            db.execute(
                "UPDATE missions SET state=?,revision=revision+1,updated=? WHERE id=?",
                params![next, now(), id],
            )?;
            say(&format!("已请求 {next}。"))
        }
        Intent::Bind(uuid) => {
            if s.cfg.supervisor.master_bindings.get(&n.to_string()) != Some(&uuid) {
                return say("未获本地配置授权，不允许更换会话。");
            }
            let existing: Option<String> = db
                .query_row(
                    "SELECT thread FROM mission_sessions WHERE mission=? AND role='master'",
                    [id],
                    |r| r.get(0),
                )
                .optional()?;
            if existing.is_some_and(|v| v != uuid) {
                return say("已有不同的持久会话，不能覆盖。");
            }
            say("本地绑定已确认，继续时将恢复该会话。")
        }
        Intent::Guidance(body) => {
            db.execute(
                "INSERT INTO mission_guidance(mission,text) VALUES(?,?)",
                params![id, body],
            )?;
            db.execute(
                "UPDATE missions SET state='paused', revision=revision+1,updated=? WHERE id=?",
                params![now(), id],
            )?;
            say(&format!(
                "已保存补充要求并暂停。发送「/issue #{n} 继续」以同步到 Issue 并恢复原会话。"
            ))
        }
        Intent::Continue(_) | Intent::Resume => {
            if state == "running" || state == "queued" {
                return say("任务已在执行或排队，不重复启动。");
            }
            let count = match action {
                Intent::Continue(v) => v,
                _ => 1,
            };
            let limit = if action == Intent::Resume || count == 1 {
                target.max(round + 1)
            } else {
                round + count
            };
            db.execute("UPDATE missions SET state='queued',revision=revision+1,target=?,updated=? WHERE id=?",
                params![limit,now(),id])?;
            say(&format!("已排队，目标第 {limit} 轮。"))
        }
        _ => say(HELP),
    }
}
