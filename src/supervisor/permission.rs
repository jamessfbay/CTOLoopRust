//! Route single, bound Codex permission requests to the private Telegram poller.
use super::control;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(super) struct Recipient {
    pub bot: i64,
    pub owner: i64,
    pub issue: Option<i64>,
}

pub(crate) fn buttons(db: &Connection, notice: i64) -> Result<Option<Value>> {
    let key: Option<String> = db.query_row(
        "SELECT nonce FROM supervisor_approvals WHERE notice=? AND answer IS NULL AND deadline>unixepoch()",
        [notice], |r| r.get(0)).optional()?;
    Ok(key.map(|key| {
        json!([
            {"text":"本次允许","callback_data":format!("permit:y:{key}")},
            {"text":"拒绝","callback_data":format!("permit:n:{key}")}
        ])
    }))
}

// The poller has already verified the private sender, chat, bot and allowlist.
pub(crate) fn respond(
    db: &Connection,
    bot: i64,
    owner: i64,
    mid: i64,
    data: &str,
) -> Result<&'static str> {
    let Some((action, nonce)) = data.strip_prefix("permit:").and_then(|v| v.split_once(':')) else {
        return Ok("无效请求");
    };
    let yes = match action {
        "y" => true,
        "n" => false,
        _ => return Ok("无效请求"),
    };
    let n = db.execute(
        "UPDATE supervisor_approvals SET answer=?
        WHERE nonce=? AND answer IS NULL AND deadline>unixepoch() AND notice IN
        (SELECT id FROM mission_notices WHERE bot=? AND owner=? AND sent_id=?)",
        params![yes, nonce, bot, owner, mid],
    )?;
    if n == 0 {
        return Ok("请求已处理或已失效");
    }
    // Commit cleanup with the answer and update cursor. A finished status
    // with no final notice uses the poller's immediate delete/retry path.
    db.execute(
        "INSERT INTO supervisor_progress(bot,owner,message_id,final_notice,next_at)
         VALUES(?,?,?,0,0)",
        params![bot, owner, mid],
    )?;
    Ok(if yes {
        "已允许本次请求"
    } else {
        "已拒绝"
    })
}

fn clear(db: &Connection, notice: Option<i64>) -> Result<()> {
    // Never send a pending question from a crashed turn after recovery.
    db.execute(
        "UPDATE mission_notices SET message='Codex 权限请求已结束。'
        WHERE id IN (SELECT notice FROM supervisor_approvals WHERE ?1 IS NULL OR notice=?1)",
        [notice],
    )?;
    db.execute(
        "DELETE FROM supervisor_approvals WHERE ?1 IS NULL OR notice=?1",
        [notice],
    )?;
    Ok(())
}

pub(super) fn discard(db: &Connection) -> Result<()> {
    clear(db, None)
}

fn ask(
    db: &Connection,
    recipient: &Recipient,
    detail: &str,
    deadline: Instant,
    cancel: &dyn Fn() -> bool,
) -> Result<bool> {
    if detail.encode_utf16().count() > 3000
        || control::redact(detail) != detail
        || detail
            .chars()
            .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        || cancel()
    {
        return Ok(false);
    }
    let ttl = deadline
        .saturating_duration_since(Instant::now())
        .as_secs()
        .min(300);
    if ttl == 0 {
        return Ok(false);
    }
    let label = recipient.issue.map_or_else(
        || "Telegram Main".to_string(),
        |n| format!("PERFIT-DEV #{n}"),
    );
    let message =
        format!("Codex 权限请求 · {label}\n{detail}\n\n仅限所示范围，{ttl} 秒内未回复则拒绝。");
    let nonce = format!("{:032x}", rand::random::<u128>());
    let tx = db.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO mission_notices(bot,owner,message) VALUES(?,?,?)",
        params![recipient.bot, recipient.owner, message],
    )?;
    let notice = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO supervisor_approvals(notice,nonce,deadline) VALUES(?,?,unixepoch()+?)",
        params![notice, nonce, ttl as i64],
    )?;
    tx.commit()?;
    let result = loop {
        if cancel() || Instant::now() >= deadline {
            break false;
        }
        let answer = db
            .query_row(
                "SELECT answer FROM supervisor_approvals WHERE notice=? AND deadline>unixepoch()",
                [notice],
                |r| r.get::<_, Option<bool>>(0),
            )
            .optional()?;
        match answer {
            Some(None) => std::thread::sleep(Duration::from_millis(250)),
            Some(Some(allow)) => break allow,
            None => break false,
        }
    };
    clear(db, Some(notice))?;
    Ok(result && !cancel())
}

pub(super) fn reply(
    method: &str,
    p: &Value,
    files: Option<&Value>,
    mut approve: impl FnMut(&str) -> bool,
) -> Option<Value> {
    let reason = p["reason"].as_str().unwrap_or("");
    let cwd = p["cwd"].as_str().unwrap_or("");
    match method {
        "item/commandExecution/requestApproval" => {
            let allowed = p["command"].as_str().filter(|v|!v.trim().is_empty()).is_some_and(|cmd|{
                let network=&p["networkApprovalContext"];
                let network=if network.is_null(){String::new()}else{format!("\n网络：{network}")};
                approve(&format!("请求在沙箱外执行一次命令\n目录：{cwd}\n原因：{reason}{network}\n命令：{cmd}"))
            });
            Some(json!({"decision":if allowed {"accept"}else{"decline"}}))
        }
        "item/fileChange/requestApproval" => {
            let allowed = p["grantRoot"].is_null()
                && files.is_some_and(|paths| {
                    approve(&format!("允许本次文件修改：{paths}\n原因：{reason}"))
                });
            Some(json!({"decision":if allowed {"accept"}else{"decline"}}))
        }
        "item/permissions/requestApproval" => {
            let permissions = &p["permissions"];
            let allowed=permissions.is_object() && approve(&format!("本轮剩余时间内授权（非单条命令）\n目录：{cwd}\n原因：{reason}\n权限：{permissions}"));
            Some(
                json!({"permissions":if allowed{permissions.clone()}else{json!({})},"scope":"turn"}),
            )
        }
        "mcpServer/elicitation/request" => {
            let allowed = p["mode"] == "form"
                && p["requestedSchema"]["properties"] == json!({})
                && approve(&format!(
                    "MCP {} 请求确认：{}",
                    p["serverName"], p["message"]
                ));
            Some(if allowed {
                json!({"action":"accept","content":{}})
            } else {
                json!({"action":"decline","content":null})
            })
        }
        "item/tool/requestUserInput" => {
            let mut answers = json!({});
            if let Some([q]) = p["questions"].as_array().map(Vec::as_slice) {
                let labels: Vec<_> = q["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|o| o["label"].as_str())
                    .collect();
                if !q["isSecret"].as_bool().unwrap_or(true)
                    && labels.contains(&"Accept")
                    && labels.contains(&"Decline")
                {
                    if let Some(id) = q["id"].as_str() {
                        let yes = approve(&format!(
                            "工具请求：{}\n{}\n{}",
                            q["header"], q["question"], q["options"]
                        ));
                        answers[id] = json!({"answers":[if yes {"Accept"}else{"Decline"}]});
                    }
                }
            }
            Some(json!({"answers":answers}))
        }
        _ => None,
    }
}

impl Recipient {
    pub fn ask(
        &self,
        db: &Connection,
        detail: &str,
        deadline: Instant,
        cancel: &dyn Fn() -> bool,
    ) -> bool {
        ask(db, self, detail, deadline, cancel).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_cancelled_and_recovered_requests_cannot_grant_access() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("schema.sql"))?;
        for (notice, ttl) in [(1, -1), (2, 300), (3, 300)] {
            db.execute("INSERT INTO mission_notices(id,bot,owner,message,sent_id) VALUES(?1,10,20,'private',?1)",[notice])?;
            db.execute("INSERT INTO supervisor_approvals(notice,nonce,deadline) VALUES(?1,?1,unixepoch()+?2)",params![notice,ttl])?;
        }
        assert!(buttons(&db, 1)?.is_none());
        assert_eq!(respond(&db, 10, 20, 1, "permit:y:1")?, "请求已处理或已失效");
        assert_eq!(respond(&db, 10, 20, 2, "permit:n:2")?, "已拒绝");
        assert_eq!(respond(&db, 10, 20, 2, "permit:y:2")?, "请求已处理或已失效");
        let who = Recipient {
            bot: 10,
            owner: 20,
            issue: None,
        };
        let checks = std::cell::Cell::new(0);
        assert!(!ask(
            &db,
            &who,
            "test",
            Instant::now() + Duration::from_secs(10),
            &|| {
                checks.set(checks.get() + 1);
                checks.get() > 1
            }
        )?);
        assert_eq!(checks.get(), 2);
        assert!(buttons(&db, 4)?.is_none());
        assert!(buttons(&db, 3)?.is_some());
        discard(&db)?;
        assert_eq!(respond(&db, 10, 20, 3, "permit:y:3")?, "请求已处理或已失效");
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM mission_notices WHERE message LIKE '%private%'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            0
        );
        Ok(())
    }

    #[test]
    fn permissions_are_turn_scoped_and_unsupported_grants_are_denied() {
        let p = json!({"permissions":{"network":{"enabled":true}}});
        let method = "item/permissions/requestApproval";
        assert_eq!(
            reply(method, &p, None, |_| true).unwrap(),
            json!({"scope":"turn","permissions":p["permissions"]})
        );
        assert_eq!(
            reply(method, &p, None, |_| false).unwrap(),
            json!({"scope":"turn","permissions":{}})
        );
        let f = json!({"grantRoot":"/"});
        assert_eq!(
            reply("item/fileChange/requestApproval", &f, None, |_| panic!()).unwrap()["decision"],
            "decline"
        );
    }
}
