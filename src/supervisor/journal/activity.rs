use crate::process::hash;
use serde_json::{json, Value};
use std::{collections::HashMap, time::Duration};

/// Per CLI invocation. Command identities never leave this process; two
/// identical commands receive the same short number only within this turn.
#[derive(Default)]
pub(super) struct Activity {
    commands: HashMap<String, usize>,
    open: HashMap<String, (Duration, Option<usize>)>,
    last: Option<usize>,
    repeated: usize,
    failures: usize,
    pub count: usize,
    pub failed: usize,
    last_event: Duration,
    warned: bool,
}

impl Activity {
    pub fn quiet(&mut self, at: Duration) -> Option<u64> {
        let seconds = at.saturating_sub(self.last_event).as_secs();
        if self.warned || seconds < 120 {
            return None;
        }
        self.warned = true;
        Some(seconds)
    }

    pub fn received(&mut self, at: Duration) {
        self.last_event = at;
        self.warned = false;
    }

    pub fn record(&mut self, event: &Value, info: &mut Value, at: Duration) {
        let item = &event["item"];
        let id = item["id"].as_str();
        let mut number = item["command"]
            .as_str()
            .filter(|cmd| !cmd.is_empty())
            .map(|cmd| {
                let next = self.commands.len() + 1;
                *self.commands.entry(hash(cmd)).or_insert(next)
            });
        let started = event["type"] == "item.started";
        if let Some(key) = id {
            if started {
                self.open.insert(key.to_owned(), (at, number));
            } else if let Some((start, original)) = self.open.remove(key) {
                number = original.or(number);
                info["observed_ms"] = json!(at.saturating_sub(start).as_millis());
            }
        }
        if let Some(ms) = item["duration_ms"].as_u64() {
            info["duration_ms"] = json!(ms);
        }
        if let Some(n) = number {
            info["command_no"] = json!(n)
        }
        if started {
            return;
        }
        if item["type"] != "command_execution" {
            if item["type"] == "file_change" {
                self.last = None;
                self.failures = 0;
            }
            return;
        }
        self.count += 1;
        self.repeated = if number.is_some() && number == self.last {
            self.repeated + 1
        } else {
            1
        };
        self.last = number;
        if self.repeated > 1 {
            info["repeat_count"] = json!(self.repeated)
        }
        if self.repeated == 3 {
            info["repeat_warning"] = json!(true)
        }
        let exit = item["exit_code"].as_i64();
        let failed = event["type"] == "item.failed"
            || item["status"] == "failed"
            || exit.is_some_and(|n| n != 0);
        if failed {
            self.failed += 1;
            self.failures += 1;
            info["failure_streak"] = json!(self.failures);
            if self.failures == 3 {
                info["failure_warning"] = json!(true)
            }
            info["reason"] = json!(match exit {
                Some(1) if info["stage"] == "搜索项目内容" => "搜索返回 1，可能无匹配",
                Some(124) => "可能超时",
                Some(126) => "无法执行命令",
                Some(127) => "未找到命令",
                Some(130) => "可能被中断",
                _ => "命令未成功",
            });
        } else {
            self.failures = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_consecutive_equal_commands_warn_and_only_once() {
        let mut a = Activity::default();
        for (i, cmd) in ["cat a", "cat b", "cat a", "cat a", "cat a", "cat a"]
            .iter()
            .enumerate()
        {
            let mut info = json!({});
            a.record(&json!({"type":"item.completed","item":{"command":cmd,"type":"command_execution","exit_code":1}}),&mut info,Duration::ZERO);
            assert_eq!(info["command_no"], if i == 1 { 2 } else { 1 });
            assert_eq!(info["repeat_warning"] == true, i == 4);
            assert_eq!(info["failure_warning"] == true, i == 2);
            assert!(!info.to_string().contains("cat "));
        }
        assert_eq!(a.failed, 6);
    }

    #[test]
    fn matches_parallel_items_and_warns_once_per_quiet_interval() {
        let mut a = Activity::default();
        for id in [1, 2] {
            a.record(&json!({"type":"item.started","item":{"id":id.to_string(),"command":format!("cat {id}")}}),&mut json!({}),Duration::from_secs(id));
        }
        let mut info = json!({});
        a.record(
            &json!({"type":"item.completed","item":{"id":"2","type":"command_execution"}}),
            &mut info,
            Duration::from_secs(4),
        );
        assert_eq!(info["observed_ms"], 2000);
        assert_eq!(info["command_no"], 2);
        assert_eq!(a.quiet(Duration::from_secs(119)), None);
        assert_eq!(a.quiet(Duration::from_secs(120)), Some(120));
        assert_eq!(a.quiet(Duration::from_secs(150)), None);
        a.received(Duration::from_secs(160));
        assert_eq!(a.quiet(Duration::from_secs(280)), Some(120));
    }
}
