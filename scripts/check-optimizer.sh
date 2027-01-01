#!/usr/bin/env bash
# Recheck the development evidence. Never enter the held-out service.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
work=$(mktemp -d target/optimizer-check.XXXXXXXX)
(
  cd ../LLM-KEE
  cargo test --offline --locked --bin kee-adaptive --bin kee-optimizer
  cargo build --offline --locked --release --bin kee-adaptive --bin kee-optimizer
)
(
  cd ../PERFITRSI
  for test in meta_gate queue_feasibility replication; do
    python3 -B -m unittest discover -s tests -p "test_${test}.py"
  done
)
(
  cd ../PERFIT-Bench
  python3 -B -m unittest test_formd_reserve test_formd_history test_formd_panel
  python3 -B formd_reserve.py
) > "$work/reserve.json"
cmp tests/fixtures/formd-reserve-v1.json "$work/reserve.json"
(cd ../LLM-Runner && python3 -IB tools/paired_optimizer.py) > "$work/run.json"
python3 -IB - "$work/run.json" <<'PY'
import json
from pathlib import Path
import sys

report = json.loads(Path(sys.argv[1]).read_bytes())
for arm in ("reference","indexed","robust"):
    rows = [r["arms"][arm] for r in report["results"]]
    core = sum(r.pop("worker_cpu_us") for r in rows)
    audit = sum(r.pop("runner_review_cpu_us") for r in rows)
    print(arm, "CPU us", core, "runner + review us", audit)
expected = json.loads(Path("tests/fixtures/optimizer-dev-v1.json").read_bytes())["report"]
if report != expected or report["production_authorized"] or not report["development"]:
    raise SystemExit("Development replay drift")
print("All nine paired development runs reproduced. No promotion.")
PY
