use super::{
    intent::{parse, Intent},
    *,
};
use rusqlite::{Connection, OptionalExtension};

const HELP: &str = "发送「优化测试，迭代三轮」，或「#128 继续」「查看进度」「暂停」「恢复」「再跑两轮」「停止」。回复任务消息可补充要求。只在本地工作树执行，不推送代码。";

pub(super) fn notice(db: &Connection, mission: i64, message: &str) -> Result<()> {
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

/// Called in the same transaction as the Telegram polling cursor.
pub fn ingest(s: &Service, db: &Connection, bot: i64, message: &serde_json::Value) -> Result<()> {
    let Some(owner) = message["from"]["id"].as_i64() else {
        return Ok(());
    };
    let Some(mid) = message["message_id"].as_i64() else {
        return Ok(());
    };
    let text = message["text"].as_str().unwrap_or("").trim();
    if !s.cfg.supervisor.enabled
        || !authorized(s, owner)
        || message["chat"]["type"] != "private"
        || message["chat"]["id"] != owner
        || message["from"]["is_bot"] == true
        || text.is_empty()
        || message.get("forward_origin").is_some()
        || message.get("forward_from").is_some()
        || db.execute(
            "INSERT OR IGNORE INTO mission_input VALUES(?,?,?)",
            params![bot, owner, mid],
        )? == 0
    {
        return Ok(());
    }
    let respond = |m: Option<i64>, body: &str| reply(db, bot, owner, m, body);
    if text.starts_with('/') {
        return respond(None, HELP);
    }
    let Ok((issue, action)) = parse(text) else {
        return respond(None, HELP);
    };
    let key = format!(
        "tg-{}",
        crate::process::hash(format!("{bot}:{owner}:{mid}"))
    );
    let create = |goal: &str, rounds: u32, number: Option<i64>, state: &str| -> Result<i64> {
        ensure!((1..=20).contains(&rounds), "invalid round count");
        db.execute("INSERT INTO missions(bot,owner,issue,goal,state,target,updated,creation_key) VALUES(?,?,?,?,?,?,?,?)",
            params![bot,owner,number,goal,state,rounds,now(),key])?;
        Ok(db.last_insert_rowid())
    };
    match &action {
        Intent::Help => return respond(None, HELP),
        Intent::Denied => {
            return respond(
                None,
                "此入口仅允许本地开发和验证，不能授权发布、合并或更改权限。",
            )
        }
        Intent::New { goal, rounds }
            if issue.is_none() && message.get("reply_to_message").is_none() =>
        {
            let id = create(goal, *rounds, None, "queued")?;
            return respond(
                Some(id),
                &format!("任务 {id} 已排队，计划 {rounds} 轮。等待建立 PERFIT-DEV Issue。"),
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
    let reply_to = message["reply_to_message"]["message_id"].as_i64();
    let linked = if let Some(target) = reply_to {
        db.query_row(
            "SELECT mission FROM mission_notices WHERE bot=? AND owner=? AND sent_id=?",
            params![bot, owner, target],
            |r| r.get::<_, Option<i64>>(0),
        )
        .optional()?
        .flatten()
    } else {
        None
    };
    if reply_to.is_some() && linked.is_none() && issue.is_none() {
        return respond(None, "无法关联该消息，请指定 #Issue 编号。");
    }
    let mut stmt = db.prepare(
        "SELECT id,issue,state,round,target,last FROM missions
        WHERE bot=?1 AND owner=?2 AND (?3 IS NULL OR issue=?3) AND (?4 IS NULL OR id=?4)
        AND (?3 IS NOT NULL OR ?4 IS NOT NULL OR state NOT IN ('stopped','done')
          OR (state='done' AND NOT EXISTS(SELECT 1 FROM missions WHERE bot=?1 AND owner=?2
            AND state NOT IN ('stopped','done')))) ORDER BY id DESC LIMIT 10",
    )?;
    let rows = stmt
        .query_map(params![bot, owner, issue, linked], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, u32>(3)?,
                r.get::<_, u32>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let describe = |id: i64, n: Option<i64>, state: &str, round: u32, target: u32| {
        format!(
            "{} · {state} · {round}/{target} 轮",
            n.map_or_else(|| format!("任务 {id}"), |v| format!("PERFIT-DEV #{v}"))
        )
    };
    if rows.len() > 1 {
        let list = rows
            .iter()
            .map(|(id, n, state, r, t, _)| describe(*id, *n, state, *r, *t))
            .collect::<Vec<_>>()
            .join("\n");
        return respond(
            None,
            &format!("{list}\n请回复对应任务的消息或指定 #Issue 编号。"),
        );
    }
    let (id, n, state, round, target, last) = if let Some(row) = rows.into_iter().next() {
        row
    } else if let Some(n) = issue {
        if linked.is_some()
            || !matches!(
                action,
                Intent::Continue(_) | Intent::Bind(_) | Intent::Resume
            )
            || db.query_row(
                "SELECT EXISTS(SELECT 1 FROM missions WHERE issue=?)",
                [n],
                |r| r.get::<_, bool>(0),
            )?
        {
            return respond(None, "未找到可操作的任务。首次接管请发送「#编号 继续」。");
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
        (id, Some(n), "paused".into(), 0, 1, String::new())
    } else {
        return respond(None, HELP);
    };
    let tag = describe(id, n, &state, round, target);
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
            if n.and_then(|i| s.cfg.supervisor.master_bindings.get(&i.to_string())) != Some(&uuid) {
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
        Intent::Unknown(_) if linked.is_none() && issue.is_none() => say(HELP),
        Intent::Guidance(body) | Intent::Unknown(body) | Intent::New { goal: body, .. } => {
            db.execute(
                "INSERT INTO mission_guidance(mission,text) VALUES(?,?)",
                params![id, body],
            )?;
            db.execute(
                "UPDATE missions SET state='paused', revision=revision+1,updated=? WHERE id=?",
                params![now(), id],
            )?;
            say("已保存补充要求并暂停。发送「继续」后同步到 Issue 并恢复原会话。")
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
