#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
update=${1:?Provide the output directory of scripts/check-update.sh}
boost=${2:?Provide the output directory of scripts/check-boost.sh}
work=$(mktemp -d "$PWD/target/policies.XXXXXXXX")
frontier=$(mktemp -d "$PWD/target/frontier.XXXXXXXX")
echo "Writing policy search to $work and branch replay to $frontier"
export TMPDIR="$work"
(
  cd engines/kee-search
  rustfmt --edition 2024 --check src/bin/kee-policy.rs
  cargo test --locked --offline --bin kee-policy
  cargo clippy --locked --offline --bin kee-policy -- -D warnings
  cargo build --release --locked --offline --bin kee-policy
)
"$py" -IB tests/test_policy_trial.py
"$py" -IB tools/policy_trial.py "$update" "$boost" "$work"
"$py" -IB tools/policy_frontier.py "$work" "$frontier"
"$py" -IB tests/check_policy_frontier.py "$work" "$frontier"
