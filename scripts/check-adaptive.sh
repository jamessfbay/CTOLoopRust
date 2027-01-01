#!/usr/bin/env bash
# Verify the offline snapshot and reproduce the registered historical trial.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 -IB ../PERFIT-Bench/formd_history.py --offline
(
  cd ../LLM-KEE
  cargo test --offline --locked --bin kee-adaptive
  cargo build --offline --locked --release --bin kee-adaptive
)
python3 -IB -m unittest discover -s ../PERFIT-Bench -p test_formd_panel.py
python3 -IB -m unittest discover -s ../NOX/tools/operations -p test_adaptive_accept.py
mkdir -p target
run_dir=$(mktemp -d target/adaptive-check.XXXXXXXX)
python3 -IB tools/adaptive_trial.py --check tests/fixtures/formd-adaptive-v2.json \
  --journal "$run_dir/journal.jsonl"
printf 'Replay journal retained at %s/journal.jsonl\n' "$run_dir"
