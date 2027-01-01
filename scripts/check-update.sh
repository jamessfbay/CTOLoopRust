#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d "$PWD/target/update.XXXXXXXX")
echo "Writing update replay to $work"
export TMPDIR="$work"
(
  cd engines/kee-search
  rustfmt --edition 2024 --check src/bin/kee-update.rs
  cargo test --offline --locked --bin kee-update
  cargo clippy --offline --locked --bin kee-update -- -D warnings
  cargo build --offline --locked --release --bin kee-update
)
for name in kee-portfolio kee-synthesize; do
  if [[ ! -x "../LLM-KEE/target/release/$name" ]]; then
    echo 'Build the sibling workers first with bash scripts/check-portfolio.sh' >&2
    exit 1
  fi
done
"$py" -IB tests/test_update.py
"$py" -IB tools/update_trial.py "$work/events.jsonl" > "$work/report.json"
"$py" -IB tests/check_update.py "$work"
