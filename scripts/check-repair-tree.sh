#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
base="${1:?Pass the verified target/synthesis directory printed by scripts/check-synthesis.sh}"
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-repair-tree.rs
  cargo test --locked --offline --bin kee-repair-tree
  cargo clippy --locked --offline --bin kee-repair-tree -- -D warnings
  cargo build --locked --offline --release --bin kee-repair-tree
)
"$py" -IB tests/test_repair_tree.py
work=$(mktemp -d target/repair-tree.XXXXXXXX)
echo "Writing development results to $work"
"$py" -IB tools/repair_tree_trial.py "$base" "$work/filing.jsonl" > "$work/filing.json"
"$py" -IB tools/mature_transfer.py "$base" "$work/hotel.jsonl" > "$work/hotel.json"
"$py" -IB tests/check_repair_tree.py "$work"
