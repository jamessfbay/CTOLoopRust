#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-reflex.rs
  cargo test --locked --offline --bin kee-reflex
  cargo clippy --locked --offline --bin kee-reflex -- -D warnings
  cargo build --locked --offline --release --bin kee-reflex
)
"$py" -IB tests/test_recursive_trial.py
output=$("$py" -IB tools/recursive_trial.py)
printf '%s\n' "$output"
"$py" -IB tests/check_recursive_trial.py "${output%%$'\n'*}"
