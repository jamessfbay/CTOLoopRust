use crate::{
    github::{list, string},
    process::clip,
};
use serde_json::Value as V;
use std::collections::BTreeSet;

pub(super) fn render(issue: i64, sha: &str, plan: &V, run_id: i64, entries: &[V]) -> String {
    let mut body = format!(
        "Resolves #{issue}\n\nValidated commit `{sha}`\n\nPlaybook: {}\n\n## Acceptance criteria\n\n",
        plain_text(string(&plan["playbook"]), 80)
    );
    bullets(&mut body, &plan["exit_criteria"], 8, 500);

    let tree = plan["accepted_tree"]
        .as_str()
        .filter(|tree| !tree.is_empty());
    let final_entries: Vec<_> = entries
        .iter()
        .filter(|entry| tree.is_some() && entry["data"]["tree"].as_str() == tree)
        .collect();
    let acceptance = final_entries
        .iter()
        .rev()
        .find(|entry| entry["phase"] == "acceptance");
    let matching_policy = |entry: &&V| {
        acceptance.is_none_or(|accepted| {
            let accepted = &accepted["data"];
            let data = &entry["data"];
            data["base"] == accepted["base"] && data["policy"] == accepted["policy"]
        })
    };
    let receipts: Vec<_> = final_entries
        .iter()
        .copied()
        .filter(matching_policy)
        .filter(|entry| entry["phase"] == "receipt")
        .map(|entry| &entry["data"])
        .collect();
    let stage = if receipts
        .iter()
        .any(|receipt| receipt["stage"] == "acceptance")
    {
        "acceptance"
    } else {
        "full"
    };
    let checks: BTreeSet<_> = receipts
        .iter()
        .filter(|receipt| receipt["stage"] == stage && receipt["exit_code"] == 0)
        .map(|receipt| string(&receipt["name"]))
        .filter(|name| !name.trim().is_empty())
        .collect();
    let audited = entries.iter().any(|entry| {
        entry["phase"] == "cso"
            && entry["data"]["revision"] == sha
            && entry["data"]["findings"]
                .as_array()
                .is_some_and(Vec::is_empty)
    });
    body.push_str("\n## Checks run\n\n");
    if checks.is_empty() && !audited {
        body.push_str("No passing check receipts were recorded for the published tree.\n");
    }
    for check in checks.iter().take(40) {
        body.push_str(&format!("- {}: passed\n", plain_text(check, 120)));
    }
    if checks.len() > 40 {
        body.push_str(&format!(
            "- {} additional checks in local evidence.\n",
            checks.len() - 40
        ));
    }
    if audited {
        body.push_str("- cso static audit: passed\n");
    }

    let review = final_entries
        .iter()
        .rev()
        .copied()
        .filter(matching_policy)
        .find(|entry| entry["phase"] == "verification" && entry["data"]["pr_review"].is_object())
        .map(|entry| &entry["data"]["pr_review"]);
    for (heading, key, empty) in [
        (
            "Verification gaps",
            "verification_gaps",
            "The verifier reported no specific gaps.",
        ),
        (
            "Rollback risks",
            "rollback_risks",
            "The verifier reported no specific rollback concerns.",
        ),
    ] {
        body.push_str(&format!("\n## {heading}\n\n"));
        match review
            .and_then(|review| review.get(key))
            .filter(|notes| notes.is_array())
        {
            Some(notes) if bullets(&mut body, notes, 4, 280) => {}
            Some(_) => body.push_str(&format!("{empty}\n")),
            None => {
                body.push_str("No independent assessment was recorded for the published tree.\n")
            }
        }
    }
    body.push_str(&format!("\nLocal evidence run {run_id}\n"));
    body
}

fn bullets(body: &mut String, items: &V, limit: usize, length: usize) -> bool {
    let mut written = false;
    for item in list(items)
        .iter()
        .map(string)
        .filter(|s| !s.trim().is_empty())
        .take(limit)
    {
        body.push_str(&format!("- {}\n", plain_text(item, length)));
        written = true;
    }
    written
}

fn plain_text(value: &str, length: usize) -> String {
    let single_line = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut escaped = String::new();
    for c in clip(&single_line, length)
        .chars()
        .filter(|c| !c.is_control())
    {
        match c {
            '@' => escaped.push('＠'),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '|' | '~' => {
                escaped.push('\\');
                escaped.push(c);
            }
            _ => escaped.push(c),
        }
    }
    escaped
}
