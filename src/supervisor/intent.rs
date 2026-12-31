use anyhow::{ensure, Context, Result};

#[derive(Debug, PartialEq)]
pub enum Intent {
    New { goal: String, rounds: u32 },
    Continue(u32),
    Resume,
    Pause,
    Stop,
    StopAll,
    Status,
    Handoff,
    Compare,
    Guidance(String),
    Bind(String),
    Help,
    Unknown(String),
    Denied,
}

pub fn parse(text: &str) -> Result<(Option<i64>, Intent)> {
    let text = text.trim();
    // Inspect the entire message, including quoted or negated requests and task goals.
    if restricted(text) {
        let issue = take_issue(text).ok().and_then(|(issue, _)| issue);
        return Ok((issue, Intent::Denied));
    }
    let (issue, body) = take_issue(text)?;
    let body = body.trim();
    let unknown = || (issue, Intent::Unknown(body.to_owned()));
    if body.contains(['\r', '\n']) {
        return Ok(unknown());
    }

    let command = body.strip_prefix('/').unwrap_or(body);
    let command = command.trim_end_matches(['.', '!', '。', '！']).trim();
    let lower = command.to_ascii_lowercase();
    let key = lower
        .strip_prefix("please ")
        .or_else(|| lower.strip_prefix('请'))
        .unwrap_or(&lower)
        .trim_start();
    let query = key.trim_end_matches(['?', '？']).trim_end();
    let mut intent = match query {
        "status"
        | "progress"
        | "show status"
        | "what's the status"
        | "how's it going"
        | "how is it going"
        | "状态"
        | "查看状态"
        | "进度"
        | "查看进度"
        | "当前进度"
        | "进度怎么样"
        | "现在进度怎么样"
        | "现在怎么样了" => Intent::Status,
        "help" | "帮助" | "怎么用" | "使用说明" => Intent::Help,
        "compare" | "compare results" | "对比" | "比较" | "对比结果" => Intent::Compare,
        _ if query != key => return Ok(unknown()),
        "handoff" | "hand off" | "交接" | "移交" | "生成交接" => Intent::Handoff,
        "pause" | "pause for now" | "暂停" | "暂停一下" | "先暂停" | "先停一下" | "不要继续"
        | "先不要继续" | "别继续" | "don't continue" | "do not continue" => Intent::Pause,
        "stop" | "stop task" | "停止" | "停止任务" | "终止" | "终止任务" => {
            Intent::Stop
        }
        "stop all" | "stop all tasks" | "stop-all" | "stopall" | "全部停止" | "停止全部"
        | "停止所有任务" | "停止全部任务" => {
            ensure!(issue.is_none(), "stop all cannot target one issue");
            Intent::StopAll
        }
        "resume" | "resume task" | "恢复" | "恢复任务" | "恢复运行" => Intent::Resume,
        "continue"
        | "keep going"
        | "next round"
        | "continue next round"
        | "continue to the next round"
        | "继续"
        | "继续下一轮"
        | "下一轮" => Intent::Continue(1),
        _ => with_argument(key, command, body)?,
    };
    // Plain imperative requests can create a task; arbitrary conversation cannot.
    if issue.is_none()
        && matches!(intent, Intent::Unknown(_))
        && [
            "优化",
            "修复",
            "实现",
            "检查",
            "改进",
            "增加",
            "开发",
            "重构",
            "测试",
            "继续优化",
            "fix ",
            "improve ",
            "implement ",
            "refactor ",
            "test ",
        ]
        .iter()
        .any(|prefix| key.starts_with(prefix) && key.len() > prefix.len())
    {
        intent = new_task(&command[command.len() - key.len()..], key)?;
    }
    Ok((issue, intent))
}

fn with_argument(key: &str, command: &str, body: &str) -> Result<Intent> {
    if let Some(id) = argument(key, &["bind", "绑定"]) {
        let id = argument(id, &["codex session", "codex 会话", "session", "会话"]).unwrap_or(id);
        let id = argument(id, &["uuid", "id"]).unwrap_or(id);
        ensure!(valid_uuid(id), "expected a session UUID");
        return Ok(Intent::Bind(id.to_owned()));
    }
    let new = [
        "创建任务",
        "新建任务",
        "创建新任务",
        "create a new task",
        "create a task",
        "create task",
        "new task",
    ];
    if let Some(goal) = argument(key, &new).or_else(|| {
        if body.starts_with('/') {
            argument(key, &["new"])
        } else {
            None
        }
    }) {
        // ASCII case folding preserves byte offsets into the original goal.
        return new_task(&command[command.len() - goal.len()..], goal);
    }
    let run = [
        "继续跑",
        "继续迭代",
        "继续",
        "再跑",
        "再运行",
        "再迭代",
        "迭代",
        "跑",
        "continue for",
        "continue",
        "run another",
        "run for",
        "run",
        "iterate",
    ];
    if let Some(count) = argument(key, &run) {
        if let Some(n) = round_suffix(count) {
            return Ok(Intent::Continue(rounds(n)?));
        }
        if !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(Intent::Continue(rounds(count)?));
        }
    }
    let guidance = [
        "重点",
        "优先",
        "建议",
        "指导",
        "先不要继续，",
        "先不要继续,",
        "不要继续，",
        "focus on",
        "prioritize",
        "guidance",
        "don't continue,",
        "do not continue,",
    ];
    if argument(key, &guidance).is_some_and(|s| !s.is_empty()) {
        return Ok(Intent::Guidance(body.to_owned()));
    }
    Ok(Intent::Unknown(body.to_owned()))
}

fn restricted(text: &str) -> bool {
    // Fold full-width ASCII often emitted by Chinese input methods.
    let lower: String = text
        .chars()
        .map(|c| match c {
            '！'..='～' => ((c as u32 - 0xfee0) as u8 as char).to_ascii_lowercase(),
            _ => c.to_ascii_lowercase(),
        })
        .collect();
    let compact: String = lower.chars().filter(|c| c.is_alphanumeric()).collect();
    const BLOCKED: &str = "push pullrequest permission privilege credential password secret
        token apikey privatekey approv authoriz authoris grantaccess
        deploy merge publish 推送 推代码 推到远端 推到远程 推上去 发布 上线 部署 合并 拉取请求 权限 提权 授权 凭证 凭据
        密码 密钥 私钥 令牌 口令 批准 审批 审核 许可";
    BLOCKED
        .split_whitespace()
        .any(|word| compact.contains(word))
        || lower
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| matches!(word, "pr" | "prs"))
        || text
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| word.ends_with("PR"))
}

fn take_issue(text: &str) -> Result<(Option<i64>, String)> {
    let Some((before, rest)) = text.split_once('#') else {
        return Ok((None, text.to_owned()));
    };
    let end = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (digits, after) = rest.split_at(end);
    let issue: i64 = digits
        .parse()
        .context("expected # followed by an issue number")?;
    ensure!(
        issue > 0 && !after.contains('#'),
        "expected one positive issue number"
    );
    ensure!(
        !after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'),
        "invalid issue number"
    );
    let after = after.trim_start();
    let after = if before.trim().is_empty() {
        after.trim_start_matches([':', '：', ',', '，'])
    } else {
        after
    };
    Ok((
        Some(issue),
        format!("{} {}", before.trim_end(), after.trim_start()),
    ))
}

// English verbs require a word boundary. Chinese verbs may directly precede their object.
fn argument<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|prefix| {
        let rest = text.strip_prefix(prefix)?;
        if prefix.is_ascii()
            && !rest.is_empty()
            && !rest.starts_with(char::is_whitespace)
            && !rest.starts_with([':', '：'])
        {
            return None;
        }
        Some(
            rest.trim_start()
                .trim_start_matches([':', '：'])
                .trim_start(),
        )
    })
}

fn valid_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

fn round_suffix(text: &str) -> Option<&str> {
    [
        "轮",
        " more rounds",
        " rounds",
        " round",
        " iterations",
        " iteration",
    ]
    .iter()
    .find_map(|unit| text.strip_suffix(unit))
    .map(str::trim_end)
}

fn rounds(count: &str) -> Result<u32> {
    const ZH: &str =
        "一 二 三 四 五 六 七 八 九 十 十一 十二 十三 十四 十五 十六 十七 十八 十九 二十";
    const EN: &str = "one two three four five six seven eight nine ten eleven twelve
        thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty";
    let count = if count == "两" { "二" } else { count };
    if let Some(i) = ZH
        .split_whitespace()
        .zip(EN.split_whitespace())
        .position(|(zh, en)| count == zh || count == en)
    {
        return Ok(i as u32 + 1);
    }
    ensure!(
        count.bytes().all(|b| b.is_ascii_digit()),
        "invalid round count"
    );
    let n = count
        .parse::<u32>()
        .context("expected a round count from 1 to 20")?;
    ensure!((1..=20).contains(&n), "rounds must be in 1..=20");
    Ok(n)
}

fn new_task(original: &str, lower: &str) -> Result<Intent> {
    let (goal, rounds) = if let Some(head) = round_suffix(lower) {
        let (goal, count) = ["迭代", "再跑", "运行", " for ", " iterate ", " run ", " "]
            .iter()
            .find_map(|marker| head.rsplit_once(marker))
            .context("missing goal or round count")?;
        (&original[..goal.len()], rounds(count.trim())?)
    } else {
        (original, 1)
    };
    let goal = goal.trim_end_matches([' ', ',', '，', ';', '；']).trim();
    ensure!(!goal.is_empty(), "expected a task goal");
    // Never silently treat a second or non-terminal round directive as part of the goal.
    let remaining = &lower[..goal.len()];
    let has_count = remaining.match_indices('轮').any(|(i, _)| {
        remaining[..i]
            .trim_end()
            .ends_with(|c: char| c.is_numeric() || "零一二两三四五六七八九十百千万".contains(c))
    });
    ensure!(
        !has_count && !remaining.contains(" rounds") && !remaining.contains(" iterations"),
        "expected a single trailing round count"
    );
    Ok(Intent::New {
        goal: goal.to_owned(),
        rounds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_whole_commands_in_both_languages() {
        for (text, expected) in [
            ("继续", Intent::Continue(1)),
            ("继续下一轮", Intent::Continue(1)),
            ("再跑五轮", Intent::Continue(5)),
            ("请再跑两轮！", Intent::Continue(2)),
            ("继续 20 轮", Intent::Continue(20)),
            ("Please run five more rounds", Intent::Continue(5)),
            ("/continue 3", Intent::Continue(3)),
            ("resume", Intent::Resume),
            ("暂停一下", Intent::Pause),
            ("stop", Intent::Stop),
            ("停止所有任务", Intent::StopAll),
            ("现在进度怎么样？", Intent::Status),
            ("PROGRESS?", Intent::Status),
            ("交接", Intent::Handoff),
            ("compare", Intent::Compare),
            ("帮助", Intent::Help),
        ] {
            assert_eq!(parse(text).unwrap(), (None, expected), "{text}");
        }
    }

    #[test]
    fn preserves_goal_case_and_extracts_only_the_round_clause() {
        for (text, goal, rounds) in [
            ("创建任务 优化 KEE 迭代五轮", "优化 KEE", 5),
            (
                "优化整个系统，提高准确率，迭代五轮",
                "优化整个系统，提高准确率",
                5,
            ),
            ("创建任务 优化迭代器", "优化迭代器", 1),
            ("新建任务：优化缓存，迭代二十轮。", "优化缓存", 20),
            (
                "Create a task: Improve KEE for ten rounds",
                "Improve KEE",
                10,
            ),
            ("new task Fix Cache", "Fix Cache", 1),
        ] {
            assert_eq!(
                parse(text).unwrap(),
                (
                    None,
                    Intent::New {
                        goal: goal.into(),
                        rounds
                    }
                )
            );
        }
    }

    #[test]
    fn routes_only_one_explicit_positive_issue() {
        for text in ["#42：继续", "继续 #42", "/continue #42", "#42继续"] {
            assert_eq!(parse(text).unwrap(), (Some(42), Intent::Continue(1)));
        }
        for text in [
            "#0 继续",
            "#-1 stop",
            "#42x continue",
            "#1 stop #2",
            "#3 stop all",
            "#9223372036854775808 继续",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn requires_explicit_binding_and_a_complete_uuid() {
        let id = "019437e1-a17f-7b32-9ae4-489ce7b106ef";
        for verb in ["绑定会话", "绑定 session", "Bind session UUID:", "/bind"] {
            assert_eq!(
                parse(&format!("#7 {verb} {id}")).unwrap(),
                (Some(7), Intent::Bind(id.into()))
            );
        }
        assert_eq!(parse(id).unwrap().1, Intent::Unknown(id.into()));
        assert!(parse(&format!("bind {id} and continue")).is_err());
        assert!(parse(&format!("绑定 {}", id.replace('-', "a"))).is_err());
        assert!(parse("bind session xyz").is_err());
    }

    #[test]
    fn never_turns_guidance_or_ambiguous_prose_into_a_run() {
        for text in ["重点优化 KEE", "先不要继续，分析一下原因", "Focus on KEE"] {
            assert_eq!(parse(text).unwrap().1, Intent::Guidance(text.into()));
        }
        for text in [
            "继续吗",
            "continue?",
            "maybe continue",
            "new idea",
            "继续，然后暂停",
            "不要停止所有任务",
            "continue\nstop",
            "",
        ] {
            assert_eq!(parse(text).unwrap().1, Intent::Unknown(text.into()));
        }
    }

    #[test]
    fn rejects_invalid_counts_instead_of_defaulting_or_clamping() {
        for text in [
            "再跑零轮",
            "继续21轮",
            "再跑二十一轮",
            "continue 0",
            "run -1 rounds",
            "run 4294967296 rounds",
            "创建任务 优化迭代0轮",
            "创建任务 优化迭代21轮，再跑两轮",
            "create task Fix for 21 rounds then stop",
            "create task Fix for 21 rounds",
            "创建任务 迭代五轮",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn denies_restricted_mentions_before_interpreting_commands() {
        assert_eq!(
            parse("#7 continue without approval").unwrap(),
            (Some(7), Intent::Denied)
        );
        for text in [
            "继续，不要 push",
            "创建任务 提交PR",
            "重点检查权限",
            "新建任务 获取凭证",
            "再跑五轮然后审批",
            "创建任务 发ＰＲ",
            "new task open a pull-request",
            "#bad continue without approval",
            "create task change permissions",
            "focus on credentials",
            "bind session API_key",
            "run five rounds\ngit PUSH",
        ] {
            assert_eq!(parse(text).unwrap().1, Intent::Denied, "{text}");
        }
    }
}
