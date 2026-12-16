//! Fingerprints written by Python CTOLoop at fb59ecc.
use crate::{
    config::{Check, Repo, Workflow},
    process::hash,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn python_json(value: &Value) -> String {
    match value {
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(python_json).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(items) => {
            let mut keys: Vec<_> = items.keys().collect();
            keys.sort_unstable();
            let fields = keys
                .into_iter()
                .map(|key| format!("{}: {}", python_json(&json!(key)), python_json(&items[key])))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{{{fields}}}")
        }
        _ => {
            let mut ascii = String::new();
            for unit in value.to_string().encode_utf16() {
                if unit < 127 {
                    ascii.push(char::from(unit as u8));
                } else {
                    use std::fmt::Write;
                    write!(ascii, "\\u{unit:04x}").expect("writing to a string");
                }
            }
            ascii
        }
    }
}

fn path(value: &str) -> Option<PathBuf> {
    if value.is_empty() {
        return None;
    }
    let path = Path::new(value);
    for parent in path.ancestors() {
        if let Ok(resolved) = parent.canonicalize() {
            let tail = path.strip_prefix(parent).expect("ancestor path");
            return Some(if tail.as_os_str().is_empty() {
                resolved
            } else {
                resolved.join(tail)
            });
        }
    }
    Some(path.to_path_buf())
}

pub(crate) fn production(repo: &Repo, verify: bool) -> String {
    hash(python_json(&json!([
        verify,
        {
            "path": path(&repo.path),
            "base_branch": repo.base_branch,
            "branch_prefix": repo.branch_prefix,
            "worktree_root": path(&repo.worktree_root),
            "production_path": path(&repo.production_path),
            "production_checkout_path": path(&repo.production_checkout_path),
            "git_user_name": repo.git_user_name,
            "git_user_email": repo.git_user_email,
        },
        repo.production_commands, repo.health_checks,
    ])))
}

fn workflow(w: &Workflow) -> Value {
    let r = &w.runtime;
    json!({
        "enabled": w.enabled, "independent_verifier": w.independent_verifier,
        "decision_log": w.decision_log, "max_iterations": w.max_iterations,
        "implementation_model": w.implementation_model.trim(), "verifier_model": w.verifier_model.trim(),
        "runtime_enabled": r.enabled, "heartbeat_seconds": r.heartbeat_seconds,
        "lease_seconds": r.lease_seconds, "stalled_after_seconds": r.stalled_after_seconds,
        "max_recovery_attempts": r.max_recovery_attempts, "max_execution_attempts": r.max_execution_attempts,
        "retry_backoff_seconds": r.retry_backoff_seconds, "poll_fallback_seconds": r.poll_fallback_seconds,
        "max_wait_hours": r.max_wait_hours,
        "policy": {
            "blueprint": w.blueprint.enabled, "max_items": w.blueprint.max_items,
            "max_depth": w.blueprint.max_depth, "lean": w.blueprint.verify_lean,
            "oracle": w.oracle.enabled, "looper": w.looper.enabled,
            "replan_after": w.looper.replan_after_stalls, "pause_after": w.looper.pause_after_stalls,
            "parallel": w.strategy.allow_parallel, "workers": w.strategy.max_workers,
            "compete": w.compete.enabled, "trigger_after": w.compete.trigger_after_failures,
            "candidates": w.compete.max_candidates, "knowledge": w.knowledge.enabled,
            "record_failures": w.knowledge.record_failures,
            "record_solutions": w.knowledge.record_accepted_solutions,
            "max_calls": w.budget.max_agent_calls_per_issue, "max_tokens": w.budget.max_tokens_per_issue,
            "max_minutes": w.budget.max_runtime_minutes,
            "production": w.production.durable_update, "verify_update": w.production.verify_after_update,
        }
    })
}

pub(crate) fn delivery(
    ctx: crate::agent::ContextRun,
    base: &str,
    issue: &Value,
    triage: &Value,
    criteria: &[String],
    checks: &[Check],
) -> String {
    let commands: Vec<_> = checks
        .iter()
        .map(|c| json!([c.name, [c.argv, c.timeout_seconds]]))
        .collect();
    hash(python_json(&json!([
        base,
        issue["title"],
        crate::github::string(&issue["body"]),
        triage["playbook"],
        criteria,
        commands,
        ctx.repo.frozen_paths,
        ctx.repo.score_command,
        ctx.repo.minimize_score,
        ctx.cfg.automation.protected_paths,
        workflow(&ctx.cfg.workflow),
    ])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_use_python_key_order_spacing_and_unicode() {
        let value = json!({"z":["é", "🔍", null], "a":true});
        assert_eq!(
            python_json(&value),
            r#"{"a": true, "z": ["\u00e9", "\ud83d\udd0d", null]}"#
        );
    }
}
