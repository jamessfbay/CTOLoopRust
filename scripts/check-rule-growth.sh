#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d "$PWD/target/growth-build.XXXXXXXX")
export TMPDIR="$work"
(
  cd ../LLM-KEE
  bins=(--bin kee-residual --bin kee-carry --bin kee-rewrite --bin kee-halve --bin kee-selector --bin kee-rule-growth)
  rustfmt --edition 2024 --check src/bin/kee-rule-growth.rs
  cargo test --locked --offline --bin kee-rule-growth
  cargo clippy --locked --offline --bin kee-rule-growth -- -D warnings
  cargo build --locked --offline --release "${bins[@]}"
)
"$py" -IB tests/test_rule_growth.py
"$py" -IB tools/rule_growth_trial.py | tee "$work/run.log"
"$py" -IB tests/check_rule_growth.py "$(head -n 1 "$work/run.log")" "$@"
