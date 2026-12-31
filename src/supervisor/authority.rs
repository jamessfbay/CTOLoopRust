//! Local supervisor policy boundary. See docs/SUPERVISOR_AUTHORITY.md.
use crate::{
    process::{hash, run},
    service::Service,
};
use anyhow::{anyhow, ensure, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::{path::Path, process::Command};

const TTL_SECONDS: i64 = 60;

#[derive(Serialize)]
struct Request<'a> {
    issue: i64,
    attempt: i64,
    role: &'a str,
    operation: &'a str,
    step_hash: String,
    expires_at: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    allow: bool,
    authority_ref: String,
    issue: i64,
    attempt: i64,
    role: String,
    operation: String,
    step_hash: String,
    expires_at: i64,
}

pub fn authorize(
    s: &Service,
    issue: i64,
    attempt: i64,
    role: &str,
    operation: &str,
    input_hash: &str,
) -> Result<String> {
    check(
        &s.cfg.supervisor.authority_command,
        issue,
        attempt,
        role,
        operation,
        input_hash,
    )
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-/".contains(&b))
}

fn check(
    argv: &[String],
    issue: i64,
    attempt: i64,
    role: &str,
    operation: &str,
    input_hash: &str,
) -> Result<String> {
    ensure!(
        matches!(
            operation,
            "attachment" | "plan" | "work" | "review" | "verify" | "handoff"
        ),
        "unsupported supervisor operation"
    );
    ensure!(
        issue > 0 && attempt > 0 && identifier(role),
        "invalid supervisor scope"
    );
    ensure!(
        input_hash.len() == 64
            && input_hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "invalid supervisor input hash"
    );

    // Validated fields cannot contain the delimiter. Keep the audit ID stable across retries.
    let step_hash = hash(format!(
        "ctoloop.supervisor.v1\n{issue}\n{attempt}\n{role}\n{operation}\n{input_hash}"
    ));
    let Some((program, args)) = argv.split_first() else {
        return Ok(format!("local-only:{step_hash}"));
    };
    ensure!(
        Path::new(program).is_absolute(),
        "authority command must be absolute"
    );
    let request = Request {
        issue,
        attempt,
        role,
        operation,
        step_hash,
        expires_at: Utc::now().timestamp() + TTL_SECONDS,
    };
    let mut input = serde_json::to_string(&request)?;
    input.push('\n');
    let mut cmd = Command::new(program);
    cmd.args(args).env_clear().current_dir("/");
    // Neither command diagnostics nor parser errors are safe to publish in a handoff.
    let out = run(&mut cmd, &input, 5).map_err(|_| anyhow!("authority command failed"))?;
    ensure!(
        out.code == 0,
        "authority command failed (exit {})",
        out.code
    );
    validate(&request, &out.text, Utc::now().timestamp())
}

fn validate(request: &Request<'_>, text: &str, now: i64) -> Result<String> {
    // Serde also accepts positional arrays for structs. Only a JSON object is valid here.
    ensure!(
        text.len() <= 4096 && text.trim_start().starts_with('{'),
        "invalid authority response"
    );
    let decision: Decision =
        serde_json::from_str(text).map_err(|_| anyhow!("invalid authority response"))?;
    ensure!(decision.allow, "authority denied step");
    ensure!(
        decision.issue == request.issue
            && decision.attempt == request.attempt
            && decision.role == request.role
            && decision.operation == request.operation
            && decision.step_hash == request.step_hash
            && decision.expires_at == request.expires_at
            && (request.expires_at - TTL_SECONDS..request.expires_at).contains(&now),
        "authority scope mismatch or expired decision"
    );
    ensure!(
        identifier(&decision.authority_ref) && !decision.authority_ref.starts_with("local-only:"),
        "invalid authority reference"
    );
    Ok(decision.authority_ref)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const STEP: &str = "22294a9800b94c68ab8c7414fc9898b1e36f0707dc8f0c8a58ed437b2b6d4983";

    fn work(argv: &[&str]) -> Result<String> {
        let argv = argv.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        check(&argv, 42, 3, "worker:1", "work", &hash("fixture"))
    }

    #[test]
    fn local_only_is_scoped_and_allowlisted() -> Result<()> {
        assert_eq!(work(&[])?, format!("local-only:{STEP}"));
        let digest = hash("fixture");
        for op in ["plan", "work", "review", "verify", "handoff"] {
            assert!(check(&[], 42, 3, "master", op, &digest)?.starts_with("local-only:"));
        }
        for op in ["commit", "push", "deploy", "WORK", "work "] {
            assert!(check(&[], 42, 3, "master", op, &digest).is_err());
        }
        assert!(check(&[], 0, 3, "master", "plan", &digest).is_err());
        assert!(check(&[], 42, 0, "master", "plan", &digest).is_err());
        assert!(check(&[], 42, 3, "bad\nrole", "plan", &digest).is_err());
        assert!(check(&[], 42, 3, "master", "plan", "raw prompt").is_err());
        Ok(())
    }

    #[test]
    fn requires_one_strict_unexpired_decision_for_this_step() -> Result<()> {
        let request = Request {
            issue: 42,
            attempt: 3,
            role: "worker:1",
            operation: "work",
            step_hash: STEP.into(),
            expires_at: 1060,
        };
        let mut response = json!(request);
        response["allow"] = json!(true);
        response["authority_ref"] = json!("test:42");
        let valid = response.to_string();
        assert_eq!(validate(&request, &valid, 1059)?, "test:42");
        assert!(validate(&request, &valid, 1060).is_err());
        assert!(validate(&request, &valid, 999).is_err());
        for (key, value) in [
            ("allow", json!(false)),
            ("allow", json!("true")),
            ("issue", json!(43)),
            ("attempt", json!(4)),
            ("role", json!("master")),
            ("operation", json!("review")),
            ("step_hash", json!(hash("other"))),
            ("expires_at", json!(1061)),
            ("extra", json!(true)),
            ("authority_ref", json!("")),
            ("authority_ref", json!("local-only:spoof")),
            ("authority_ref", json!("bad\nref")),
        ] {
            let mut altered = response.clone();
            altered[key] = value;
            assert!(
                validate(&request, &altered.to_string(), 1000).is_err(),
                "{key}"
            );
        }
        for invalid in [
            "{}".into(),
            format!("{valid}{valid}"),
            format!("{{\"allow\":true,{}", &valid[1..]),
            json!([true, "test:42", 42, 3, "worker:1", "work", STEP, 1060]).to_string(),
            format!("{valid}{}", " ".repeat(4096)),
        ] {
            assert!(validate(&request, &invalid, 1000).is_err());
        }
        Ok(())
    }

    #[test]
    fn sends_only_scoped_metadata_to_configured_command() -> Result<()> {
        let script = r#"
            test "$1" = "fixed arg" && test "$PWD" = / && test -z "$HOME" || exit 1
            IFS= read -r request || exit 2
            case "$request" in
                *fixture*) exit 3 ;;
                *"$2"*) printf '{"allow":true,"authority_ref":"test:ok",%s\n' "${request#?}" ;;
                *) exit 4 ;;
            esac
        "#;
        assert_eq!(
            work(&["/bin/sh", "-c", script, "test", "fixed arg", STEP])?,
            "test:ok"
        );
        Ok(())
    }

    #[test]
    fn command_errors_never_fall_back_or_disclose_diagnostics() {
        assert!(work(&["policy"]).is_err());
        for script in ["echo private >&2; exit 124", "echo private", "exit 1"] {
            let err = work(&["/bin/sh", "-c", script]).unwrap_err();
            assert!(!format!("{err:#}").contains("private"));
        }
    }
}
