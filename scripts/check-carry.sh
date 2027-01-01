#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d "$PWD/target/carry-build.XXXXXXXX")
export TMPDIR="$work"
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-{residual,carry}.rs
  cargo test --locked --offline --bin kee-residual --bin kee-carry
  cargo clippy --locked --offline --bin kee-residual --bin kee-carry -- -D warnings
  cargo build --locked --offline --release --bin kee-residual --bin kee-carry
)
"$py" -IB tests/test_residual_budget.py
"$py" -IB tests/test_carry.py
if [[ $# == 0 ]]; then
  "$py" -IB tools/residual_budget.py | tee "$work/prior.log"
  prior=$(head -n 1 "$work/prior.log")
else
  prior=$1
fi
"$py" -IB tools/residual_fast.py | tee "$work/fast.log"
"$py" -IB tools/residual_carry.py | tee "$work/paired.log"
"$py" -IB tests/check_carry.py "$(head -n 1 "$work/paired.log")" "$prior" "$(head -n 1 "$work/fast.log")"
