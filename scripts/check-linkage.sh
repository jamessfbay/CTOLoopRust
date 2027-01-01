#!/usr/bin/env bash
# Local cached inputs only. A reproduced hold is a successful replay.
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
(
    cd ../LLM-KEE
    rustfmt --edition 2024 --check src/bin/kee-linkage.rs
    cargo test --offline --locked --bin kee-linkage
    cargo clippy --offline --locked --bin kee-linkage -- -D warnings
    cargo build --offline --locked --release --bin kee-linkage
)
(
    cd ../PERFITRSI
    "$py" -B -m unittest discover -s tests -p test_replication.py
    "$py" -B -m unittest discover -s tests -p 'test_*gate.py'
)
"$py" -IB tests/test_linkage.py
mkdir -p target
work=$(mktemp -d target/linkage.XXXXXXXX)
echo "Writing local replay to $work"
"$py" -IB tools/linkage_trial.py "$work/events.jsonl" > "$work/report.json"
"$py" -IB tools/verify_linkage.py "$work"
"$py" -IB tests/check_linkage_drift.py "$work"
