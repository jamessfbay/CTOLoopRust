#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
(
  cd ../PERFITRSI
  python3 -B -m unittest discover -s tests -p test_queue_feasibility.py
  python3 -B -m unittest discover -s tests -p test_meta_gate.py
)
mkdir -p target
run_dir=$(mktemp -d target/capacity-check.XXXXXXXX)
python3 -IB tools/disclosure_feasibility.py > "$run_dir/recomputed.json"
cmp tests/fixtures/formd-capacity-v2.json "$run_dir/recomputed.json"
status=0
python3 -IB tools/disclosure_feasibility.py --preflight || status=$?
test "$status" = 2
