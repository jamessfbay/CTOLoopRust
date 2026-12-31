#!/usr/bin/env bash
# Reproduce an existing decision. A hold is a valid replay result.
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# > 1 )) || [[ $# == 1 && "$1" != --offline ]]; then
  echo 'Usage: bash scripts/check-disclosures.sh [--offline]' >&2
  exit 2
fi
python3 -I -B ../PERFIT-Bench/formd_history.py "$@"
(
  cd ../LLM-KEE
  cargo test --offline --locked --bin kee-venture
  cargo build --offline --locked --release --bin kee-venture
)
python3 -I -B -m unittest discover -s ../PERFIT-Bench -p test_formd_history.py
python3 -I -B -m unittest discover -s ../NOX/tools/operations -p test_disclosure_accept.py
mkdir -p target
run_dir=$(mktemp -d target/formd-check.XXXXXXXX)
python3 -I -B tools/disclosure_trial.py --check tests/fixtures/formd-review-v1.json \
  --journal "$run_dir/journal.jsonl"
printf 'Replay journal retained at %s/journal.jsonl\n' "$run_dir"
