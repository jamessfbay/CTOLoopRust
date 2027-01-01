#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
prior=${1:?Supply the output directory of bash scripts/check-shift.sh}
work=$(mktemp -d "$PWD/target/boost.XXXXXXXX")
echo "Writing pair replay to $work"
export TMPDIR="$work"
(
  cd engines/kee-search
  rustfmt --edition 2024 --check src/bin/kee-boost.rs
  cargo test --locked --offline --bin kee-boost
  cargo clippy --locked --offline --bin kee-boost -- -D warnings
  cargo build --release --locked --offline --bin kee-boost
)
"$py" -IB tests/test_boost.py
"$py" -IB tools/boost_trial.py "$prior" "$work"
"$py" -IB tests/check_boost.py "$work"
