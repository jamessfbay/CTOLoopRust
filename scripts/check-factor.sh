#!/usr/bin/env bash
# Verify paired development results without opening independent evaluation panels.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
work=$(mktemp -d target/factor-review.XXXXXXXX)
echo "Reports and attempt journals in $work"
(
  cd ../LLM-KEE
  cargo test --offline --locked --bin kee-factor
  cargo build --offline --locked --release --bin kee-factor
)
python3 -B -m unittest discover -s tests -p test_review_ledger.py
(cd ../PERFITRSI && python3 -B -m unittest discover -s tests -p test_replication.py)
for mode in forward reverse; do
  set --
  if [[ "$mode" == reverse ]]; then set -- --reverse; fi
  python3 -IB ../LLM-Runner/tools/factor_review.py "$work/$mode.jsonl" "$@" > "$work/$mode.json"
  python3 -IB tools/review_ledger.py "$mode" "$work/$mode.json" "$work/$mode.jsonl"
done
