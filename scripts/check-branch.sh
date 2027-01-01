#!/usr/bin/env bash
# Development only. This replay never opens a reserved evaluation panel.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
work=$(mktemp -d target/branch-review.XXXXXXXX)
echo "Attempt journal: $work/events.jsonl"
(
  cd ../LLM-KEE
  cargo test --offline --locked --bin kee-branch
  cargo build --offline --locked --release --bin kee-branch
)
(cd ../LLM-Runner && python3 -B -m unittest discover -s tests -p test_branch_review.py)
(cd ../PERFITRSI && python3 -B -m unittest discover -s tests -p test_replication.py)
python3 -IB ../LLM-Runner/tools/branch_review.py "$work/events.jsonl" > "$work/replay.json"
python3 -IB tools/review_ledger.py branch "$work/replay.json" "$work/events.jsonl"
