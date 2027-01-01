#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
prior=${1:?Supply the output directory of bash scripts/check-features.sh}
work=$(mktemp -d "$PWD/target/shift.XXXXXXXX")
echo "Writing shift replay to $work"
export TMPDIR="$work"
(
  cd engines/kee-search
  rustfmt --edition 2024 --check src/bin/kee-shift.rs
  cargo test --locked --offline --bin kee-shift
  cargo clippy --locked --offline --bin kee-shift -- -D warnings
  cargo build --release --locked --offline --bin kee-shift
)
"$py" -IB tests/test_shift.py
"$py" -IB tools/shift_trial.py "$prior" "$work"
"$py" -IB tests/check_shift.py "$work"
