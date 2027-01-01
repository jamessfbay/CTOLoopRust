#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-synthesize.rs
  cargo test --locked --offline --bin kee-synthesize
  cargo clippy --locked --offline --bin kee-synthesize -- -D warnings
  cargo build --locked --offline --release --bin kee-synthesize
)
"$py" -IB tests/test_synthesis.py
mkdir -p target
work=$(mktemp -d target/synthesis.XXXXXXXX)
echo "Writing local replay to $work"
"$py" -IB tools/synthesis_trial.py "$work/events.jsonl" > "$work/report.json"
"$py" -IB tests/check_synthesis.py "$work"
"$py" -IB tools/synthesis_capacity.py "$work" > "$work/capacity.json"
"$py" -IB - "$work/capacity.json" <<'PY'
from hashlib import sha256
from pathlib import Path
import sys
if sha256(Path(sys.argv[1]).read_bytes()).hexdigest()!="a8e2a54da2aed453bb45a01288f8e4df15312a7525bcfe4cc3cd45dd93f79d06":
    raise ValueError("candidate frontier drift")
print("Verified 36 candidate programs on six windows. All outcomes masked.")
PY
