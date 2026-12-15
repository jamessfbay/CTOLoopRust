use super::Bot;
use crate::{
    config::Repo,
    github::{list, string},
    process::clip,
};
use anyhow::{bail, ensure, Context, Result};
use chrono::Utc;
use rusqlite::params;
use serde_json::Value as V;

const HELP: &str = "\
/repos · 查看已配置的项目
/issues [open|closed|all] [页码] · 查看 Issue 列表
/issue 编号 · 查看详情
/activity 编号 [页码] · 查看 GitHub 时间线
/subscribe · 订阅项目的 Issue 动态
/unsubscribe · 取消订阅
/subscriptions · 查看订阅
/create 标题 | 正文 · 新建 Issue
/comment 编号 正文 · 添加评论
/close 编号 · 关闭 Issue
/reopen 编号 · 重新打开 Issue
/label 编号 add|remove 标签 · 管理标签
/assign 编号 add|remove 用户名 · 管理负责人

多仓库时在命令后加 --repo owner/repo，例如 /issue --repo owner/repo 42。";

pub(super) fn split_word(text: &str) -> (&str, &str) {
    text.split_once(char::is_whitespace)
        .map_or((text, ""), |(word, tail)| (word, tail.trim_start()))
}

fn positive(text: &str) -> Result<i64> {
    let n = text.parse::<i64>().context("请输入正整数编号或页码。")?;
    ensure!(n > 0, "请输入正整数编号或页码。");
    Ok(n)
}

fn page(text: &str) -> Result<u64> {
    if text.is_empty() {
        Ok(1)
    } else {
        Ok(positive(text)? as u64)
    }
}

fn github<T>(result: Result<T>) -> Result<T> {
    result.map_err(|_| anyhow::anyhow!("GitHub 请求失败。请检查 Issue、仓库权限或 GitHub 连接。"))
}

pub(super) fn issue_url(repo: &str, number: i64) -> String {
    format!("https://github.com/{repo}/issues/{number}")
}

fn names(issue: &V, field: &str, key: &str) -> Vec<String> {
    list(&issue[field])
        .iter()
        .filter_map(|row| row[key].as_str().map(str::to_owned))
        .collect()
}

impl Bot<'_> {
    pub(super) fn command(&self, chat: i64, command: &str, args: &str) -> Result<String> {
        let repos = || {
            self.service
                .cfg
                .repositories
                .iter()
                .map(|r| r.repository.as_str())
        };
        match command {
            "/start" | "/help" => return Ok(HELP.into()),
            "/repos" => return Ok(repos().collect::<Vec<_>>().join("\n")),
            "/subscriptions" => return self.subscriptions(chat),
            "/issues" | "/issue" | "/activity" | "/subscribe" | "/unsubscribe" => (),
            "/create" | "/comment" | "/close" | "/reopen" | "/label" | "/assign" => {
                ensure!(
                    self.settings.allow_issue_writes,
                    "此 Bot 的 GitHub 写操作未启用。"
                );
            }
            _ => bail!("未知命令。发送 /help 查看可用命令。"),
        }
        let (flag, rest) = split_word(args);
        let (repo_name, args) = if flag == "--repo" {
            let (name, rest) = split_word(rest);
            (Some(name), rest)
        } else {
            (None, args)
        };
        let repo = match repo_name {
            Some(name) => self
                .service
                .cfg
                .repositories
                .iter()
                .find(|r| r.repository.eq_ignore_ascii_case(name))
                .context("该项目未配置。发送 /repos 查看可用项目。")?,
            None => self
                .service
                .cfg
                .repo(None)
                .map_err(|_| anyhow::anyhow!("请加 --repo owner/repo 选择项目。"))?,
        };
        match command {
            "/subscribe" | "/unsubscribe" => {
                ensure!(args.is_empty(), "订阅命令只接受可选的 --repo owner/repo。");
                self.subscribe(chat, &repo.repository, command == "/subscribe")
            }
            "/issues" => show_issues(repo, args),
            "/create" => create_issue(repo, args),
            _ => {
                let (number, rest) = split_word(args);
                let number = positive(number)?;
                let issue = github(repo.issue_resource(number))?;
                let url = issue_url(&repo.repository, number);
                match command {
                    "/issue" => {
                        ensure!(rest.is_empty(), "用法 /issue 编号");
                        Ok(show_issue(&issue, &url))
                    }
                    "/activity" => show_activity(repo, number, page(rest)?, &url),
                    "/comment" => {
                        ensure!(!rest.is_empty(), "用法 /comment 编号 正文");
                        github(repo.comment(number, rest))?;
                        Ok(format!("评论已添加\n{url}"))
                    }
                    "/close" | "/reopen" => {
                        ensure!(rest.is_empty(), "用法 {command} 编号");
                        let desired = if command == "/close" {
                            "closed"
                        } else {
                            "open"
                        };
                        if issue["state"] != desired {
                            github(repo.gh(&["issue", &command[1..], &number.to_string()]))?;
                        }
                        let status = if desired == "closed" {
                            "已关闭"
                        } else {
                            "已打开"
                        };
                        Ok(format!("Issue #{number} {status}\n{url}"))
                    }
                    "/label" | "/assign" => change_issue(repo, number, command, rest, &url),
                    _ => unreachable!(),
                }
            }
        }
    }

    fn subscribe(&self, chat: i64, repo: &str, enable: bool) -> Result<String> {
        let db = self.service.db.conn()?;
        if enable {
            db.execute(
                "INSERT OR IGNORE INTO telegram_subscriptions (bot_id, repository, chat_id, subscribed_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![self.id, repo, chat, Utc::now().timestamp()],
            )?;
            Ok(format!("已订阅 {repo} 的 Issue 动态。"))
        } else {
            db.execute(
                "DELETE FROM telegram_subscriptions WHERE bot_id=?1 AND repository=?2 AND chat_id=?3",
                params![self.id, repo, chat],
            )?;
            Ok(format!("已取消 {repo} 的 Issue 订阅。"))
        }
    }

    fn subscriptions(&self, chat: i64) -> Result<String> {
        let db = self.service.db.conn()?;
        let mut statement = db.prepare(
            "SELECT repository FROM telegram_subscriptions WHERE bot_id=?1 AND chat_id=?2 ORDER BY repository",
        )?;
        let repos = statement
            .query_map(params![self.id, chat], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let active = repos
            .iter()
            .filter(|name| self.service.cfg.repo(Some(name)).is_ok())
            .map(String::as_str)
            .collect::<Vec<_>>();
        Ok(if active.is_empty() {
            "当前没有订阅。".into()
        } else {
            active.join("\n")
        })
    }
}

fn show_issues(repo: &Repo, args: &str) -> Result<String> {
    const SIZE: usize = 10;
    let (state, page_arg) = split_word(args);
    let (state, page) = match state {
        "" => ("open", 1),
        "open" | "closed" | "all" => (state, page(page_arg)?),
        _ => bail!("用法 /issues [open|closed|all] [页码]"),
    };
    let rows = github(repo.issue_page("", page, SIZE, &[&format!("state={state}")]))?;
    let mut lines = vec![format!("{} · {state} · 第 {page} 页", repo.repository)];
    for issue in rows
        .iter()
        .filter(|issue| issue.get("pull_request").is_none())
    {
        if let Some(number) = issue["number"].as_i64() {
            lines.push(format!(
                "#{number} {}\n{}",
                clip(string(&issue["title"]), 120),
                issue_url(&repo.repository, number)
            ));
        }
    }
    if lines.len() == 1 {
        lines.push("本页没有 Issue。".into());
    }
    if rows.len() == SIZE {
        lines.push(format!(
            "/issues --repo {} {state} {}",
            repo.repository,
            page + 1
        ));
    }
    Ok(lines.join("\n"))
}

fn show_issue(issue: &V, url: &str) -> String {
    format!(
        "#{} {}\n状态 {} · 评论 {}\n标签 {}\n负责人 {}\n{url}\n\n{}",
        issue["number"],
        clip(string(&issue["title"]), 200),
        string(&issue["state"]),
        issue["comments"],
        clip(&names(issue, "labels", "name").join(", "), 200),
        clip(&names(issue, "assignees", "login").join(", "), 200),
        clip(string(&issue["body"]), 1400),
    )
}

fn show_activity(repo: &Repo, number: i64, page: u64, url: &str) -> Result<String> {
    const SIZE: usize = 10;
    let rows = github(repo.issue_page(&format!("/{number}/timeline"), page, SIZE, &[]))?;
    let mut lines = vec![format!("#{number} GitHub 时间线 · 第 {page} 页\n{url}")];
    for row in &rows {
        let actor = row["actor"]["login"]
            .as_str()
            .or(row["user"]["login"].as_str())
            .unwrap_or("");
        let kind = string(&row["event"]);
        let context = match kind {
            "labeled" | "unlabeled" => string(&row["label"]["name"]),
            "assigned" | "unassigned" => string(&row["assignee"]["login"]),
            "renamed" => string(&row["rename"]["to"]),
            "commented" => string(&row["body"]),
            _ => "",
        };
        lines.push(format!(
            "{} {} {kind} {}",
            string(&row["created_at"]),
            actor,
            clip(context, 120)
        ));
    }
    if rows.is_empty() {
        lines.push("本页没有事件。".into());
    }
    if rows.len() == SIZE {
        lines.push(format!(
            "/activity --repo {} {number} {}",
            repo.repository,
            page + 1
        ));
    }
    Ok(lines.join("\n"))
}

fn create_issue(repo: &Repo, args: &str) -> Result<String> {
    let (title, body) = args.split_once('|').unwrap_or((args, ""));
    let title = title.trim();
    ensure!(!title.is_empty(), "用法 /create 标题 | 正文");
    let url = github(repo.gh(&["issue", "create", "--title", title, "--body", body.trim()]))?;
    let url = url.lines().last().unwrap_or_default();
    Ok(format!("Issue 已创建\n{url}"))
}

fn change_issue(repo: &Repo, number: i64, command: &str, args: &str, url: &str) -> Result<String> {
    let (action, value) = split_word(args);
    let flag = match (command, action) {
        ("/label", "add") => "--add-label",
        ("/label", "remove") => "--remove-label",
        ("/assign", "add") => "--add-assignee",
        ("/assign", "remove") => "--remove-assignee",
        _ => bail!("用法 {command} 编号 add|remove 名称"),
    };
    ensure!(!value.is_empty(), "用法 {command} 编号 add|remove 名称");
    github(repo.gh(&["issue", "edit", &number.to_string(), flag, value]))?;
    Ok(format!("Issue #{number} 已更新\n{url}"))
}
