#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
prior=${1:?Supply the output directory of bash scripts/check-update.sh}
"$py" -IB tests/check_update.py "$prior"
work=$(mktemp -d "$PWD/target/features.XXXXXXXX")
echo "Writing feature replay to $work"
export TMPDIR="$work"
(
  cd engines/kee-search
  rustfmt --edition 2024 --check src/bin/kee-{features,revise,inherit}.rs
  bins=(--bin kee-features --bin kee-revise --bin kee-inherit)
  cargo test --locked --offline "${bins[@]}"
  cargo clippy --locked --offline "${bins[@]}" -- -D warnings
  cargo build --release --locked --offline "${bins[@]}"
)
"$py" -IB tests/test_features.py
"$py" -IB tools/feature_trial.py "$prior" "$work"
"$py" -IB tests/check_features.py "$work"
