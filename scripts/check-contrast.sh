#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-contrast.rs
  cargo test --locked --offline --bin kee-contrast
  cargo clippy --locked --offline --bin kee-contrast -- -D warnings
  cargo build --locked --offline --release --bin kee-contrast
)
mkdir -p target
work=$(mktemp -d target/contrast.XXXXXXXX)
echo "Writing local development replay to $work"
"$py" -IB tools/contrast_trial.py "$work/events.jsonl" > "$work/report.json"
"$py" -IB tests/check_contrast.py "$work"
"$py" -IB tools/contrast_preflight.py "$work" > "$work/capacity.json"
"$py" -IB tests/check_capacity.py "$work/capacity.json"
