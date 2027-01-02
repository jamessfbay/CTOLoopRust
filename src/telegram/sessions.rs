//! Session selection is local to the authenticated chat, even while Codex is busy.
use super::*;
use rusqlite::Connection;

struct Active {
    id: i64,
    issue: i64,
    elapsed: i64,
    stage: String,
    progress: Option<i64>,
    thread: Option<String>,
    stopping: bool,
}

fn label(issue: i64) -> String {
    if issue == 0 {
        "Telegram Main".into()
    } else {
        format!("Issue #{issue}")
    }
}

fn running(db: &Connection, bot: i64, owner: i64) -> Result<Vec<Active>> {
    let mut query = db.prepare(
        "SELECT s.id,s.issue,max(0,unixepoch()-s.started),
        COALESCE(p.stage,'启动 Codex'),
        s.thread,s.stopping OR (s.issue!=0 AND NOT EXISTS(
            SELECT 1 FROM missions m JOIN mission_turns t ON t.mission=m.id
            WHERE t.id=s.turn AND m.attempt=t.attempt AND m.state='running')),p.id
        FROM supervisor_live_sessions s
        LEFT JOIN supervisor_progress p ON p.id=(
            SELECT candidate.id FROM supervisor_progress candidate
            LEFT JOIN supervisor_issue_progress i ON i.progress_id=candidate.id
            WHERE candidate.bot=s.bot AND candidate.owner=s.owner AND candidate.final_notice IS NULL
            AND (candidate.id=s.progress OR (i.issue=s.issue AND i.stage='agent:working'))
            ORDER BY candidate.id DESC LIMIT 1)
        WHERE s.bot=? AND s.owner=? ORDER BY s.issue",
    )?;
    let rows = query.query_map(params![bot, owner], |r| {
        Ok(Active {
            id: r.get(0)?,
            issue: r.get(1)?,
            elapsed: r.get(2)?,
            stage: r.get(3)?,
            thread: r.get(4)?,
            stopping: r.get(5)?,
            progress: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl Bot<'_> {
    pub(super) fn session_command(
        &self,
        db: &Connection,
        owner: i64,
        name: &str,
        args: &str,
    ) -> Result<()> {
        let sessions = running(db, self.id, owner)?;
        if !args.is_empty() {
            let target = sessions.iter().find(|s| {
                name == "/close"
                    && !s.stopping
                    && (args.eq_ignore_ascii_case(&format!("S{}", s.id))
                        || (s.issue == 0 && args.eq_ignore_ascii_case("main"))
                        || (s.issue > 0 && args == format!("#{}", s.issue)))
            });
            if let Some(s) = target {
                self.stop_session(db, owner, s)?;
            } else {
                self.cancel_reply(db,owner,"未匹配到运行中的会话。用 /sessions 查看，发送 /close S12、/close main 或 /close #4 停止一个会话。")?;
            }
            return Ok(());
        }
        let queued: i64 = db.query_row(
            "SELECT count(*) FROM missions WHERE bot=? AND owner=? AND state='queued'",
            params![self.id, owner],
            |r| r.get(0),
        )?;
        let issues = sessions.iter().filter(|s| s.issue != 0).count();
        let mut text = format!(
            "运行中的主会话：{} · Issue {issues}/{} · 排队 {queued}",
            sessions.len(),
            self.service.cfg.supervisor.max_concurrent_issues
        );
        for s in &sessions {
            let stage = if s.stopping { "停止中" } else { &s.stage };
            let details = s
                .progress
                .filter(|_| name == "/sessions" && self.service.cfg.supervisor.native_codex);
            let tid = s
                .thread
                .as_deref()
                .filter(|_| details.is_none())
                .and_then(|v| v.get(v.len().saturating_sub(8)..))
                .map(|suffix| format!(" · …{suffix}"))
                .unwrap_or_default();
            let mut entry = format!(
                "\n\nS{} · {} · {}分{:02}秒{tid}\n{}",
                s.id,
                label(s.issue),
                s.elapsed / 60,
                s.elapsed % 60,
                clip(stage, 36)
            );
            if let Some(progress) = details {
                super::progress::append_sessions(db, progress, s.thread.as_deref(), &mut entry)?;
            }
            // Keep each Main and its projects together across Telegram's message limit.
            if name == "/sessions"
                && text.encode_utf16().count() + entry.encode_utf16().count() > 3900
            {
                self.cancel_reply(db, owner, &text)?;
                text.clear();
            }
            text.push_str(&entry);
        }
        let menu = name == "/close" && sessions.iter().any(|s| !s.stopping);
        if menu {
            text.push_str("\n\n点击停止对应回合，不回滚文件，不删除历史。按钮 5 分钟内有效。");
        } else if !sessions.is_empty() {
            text.push_str("\n\n/close 选择要停止的会话。");
        }
        let notice = self.cancel_reply(db, owner, &text)?;
        db.execute(
            "DELETE FROM telegram_close_choices WHERE expires<=unixepoch()",
            [],
        )?;
        if menu {
            for s in sessions.iter().filter(|s| !s.stopping) {
                db.execute("INSERT INTO telegram_close_choices(notice,session,expires) VALUES(?,?,unixepoch()+300)",params![notice,s.id])?;
            }
        }
        Ok(())
    }

    fn stop_session(&self, db: &Connection, owner: i64, s: &Active) -> Result<()> {
        let text = if s.issue == 0 {
            let publishing:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM supervisor_publications WHERE bot=? AND owner=? AND status='running')",params![self.id,owner],|r|r.get(0))?;
            if publishing {
                "发布操作进行中，未中断发布。请在发布结束后重试。".into()
            } else {
                db.execute("DELETE FROM supervisor_release_context", [])?;
                db.execute("UPDATE supervisor_live_sessions SET stopping=1 WHERE id=? AND owner=? AND bot=? AND issue=0",params![s.id,owner,self.id])?;
                format!("已请求停止 Telegram Main S{}，等待 Codex 退出。", s.id)
            }
        } else {
            crate::supervisor::stop_issue(db, self.id, owner, s.issue)?
        };
        self.cancel_reply(db, owner, &text)?;
        Ok(())
    }

    pub(super) fn close_callback(
        &self,
        db: &Connection,
        owner: i64,
        mid: Option<i64>,
        key: &str,
    ) -> Result<&'static str> {
        let Some((notice, id)) = key
            .split_once(':')
            .and_then(|(n, s)| Some((n.parse::<i64>().ok()?, s.parse::<i64>().ok()?)))
        else {
            return Ok("无效请求");
        };
        let valid:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM telegram_close_choices c JOIN mission_notices n ON n.id=c.notice
            WHERE n.bot=? AND n.owner=? AND n.sent_id=? AND c.notice=? AND c.session=? AND c.expires>unixepoch())",
            params![self.id,owner,mid,notice,id],|r|r.get(0))?;
        if valid {
            if let Some(s) = running(db, self.id, owner)?
                .iter()
                .find(|s| s.id == id && !s.stopping)
            {
                self.stop_session(db, owner, s)?;
                db.execute(
                    "DELETE FROM telegram_close_choices WHERE notice=?",
                    [notice],
                )?;
                return Ok("请求已处理");
            }
        }
        Ok("会话已结束或菜单已失效，请重新发送 /close")
    }
}

pub(super) fn keyboard(db: &Connection, notice: i64) -> Result<Vec<V>> {
    let mut stmt=db.prepare("SELECT s.id,s.issue FROM telegram_close_choices c JOIN supervisor_live_sessions s ON s.id=c.session
        WHERE c.notice=? AND c.expires>unixepoch() AND NOT s.stopping ORDER BY s.issue")?;
    let rows=stmt.query_map([notice],|r|{
        let id:i64=r.get(0)?;
        let name=label(r.get(1)?);
        Ok(json!([{"text":format!("停止 S{id} · {name}"),"callback_data":format!("close:{notice}:{id}")}]))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
