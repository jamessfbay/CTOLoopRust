#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-portfolio.rs
  cargo test --locked --offline --bin kee-portfolio
  cargo clippy --locked --offline --bin kee-portfolio -- -D warnings
  cargo build --release --locked --offline --bin kee-portfolio --bin kee-synthesize
)
"$py" -IB tests/test_portfolio.py
mkdir -p target
work=$(mktemp -d target/portfolio.XXXXXXXX)
echo "Writing local replay to $work"
"$py" -IB tools/portfolio_trial.py "$work/events.jsonl" > "$work/report.json"
"$py" -IB tests/check_portfolio.py "$work"
