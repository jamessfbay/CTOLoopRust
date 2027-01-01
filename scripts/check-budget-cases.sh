#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-budget.rs src/bin/kee-stock.rs
  cargo test --locked --offline --bin kee-budget --bin kee-stock
  cargo clippy --locked --offline --bin kee-budget --bin kee-stock -- -D warnings
  cargo build --locked --release --offline --bin kee-budget --bin kee-stock
)
"$py" -IB tests/test_budget_cases.py
if [[ $# == 1 ]]; then
  "$py" -IB tools/challenge_budget.py "$1"
fi
"$py" -IB tools/rct_budget.py
"$py" -IB tools/stock_budget.py
