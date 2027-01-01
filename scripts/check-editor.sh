#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
prior=${1:?Supply the output directory of bash scripts/check-update.sh}
"$py" -IB tests/check_update.py "$prior"
work=$(mktemp -d "$PWD/target/editor.XXXXXXXX")
echo "Writing editor replay to $work"
export TMPDIR="$work"
(
  cd engines/kee-search
  rustfmt --edition 2024 --check src/bin/kee-{editor,inherit}.rs
  bins=(--bin kee-editor --bin kee-inherit)
  cargo test --locked --offline "${bins[@]}"
  cargo clippy --locked --offline "${bins[@]}" -- -D warnings
  cargo build --release --locked --offline "${bins[@]}"
)
"$py" -IB tests/test_editor.py
"$py" -IB tools/editor_trial.py "$prior" "$work/events.jsonl"
"$py" -IB tests/check_editor.py "$work"
"$py" -IB tools/editor_capacity.py > "$work/capacity.json"
"$py" -IB tests/check_editor_capacity.py "$work/capacity.json"
