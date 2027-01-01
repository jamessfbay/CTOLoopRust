#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d "$PWD/target/rewrite-build.XXXXXXXX")
export TMPDIR="$work"
(
  cd ../LLM-KEE
  bins=(--bin kee-residual --bin kee-carry --bin kee-rewrite --bin kee-halve)
  rustfmt --edition 2024 --check src/bin/kee-{residual,carry,rewrite,halve}.rs
  cargo test --locked --offline "${bins[@]}"
  cargo clippy --locked --offline "${bins[@]}" -- -D warnings
  cargo build --locked --offline --release "${bins[@]}"
)
"$py" -IB tests/test_rewrite.py
"$py" -IB tools/rewrite_trial.py | tee "$work/first.log"
first=$(head -n 1 "$work/first.log")
"$py" -IB tests/check_rewrite.py "$first"
"$py" -IB tools/halve_trial.py | tee "$work/second.log"
second=$(head -n 1 "$work/second.log")
"$py" -IB tools/rewrite_resample.py | tee "$work/resample.log"
third=$(head -n 1 "$work/resample.log")
"$py" -IB tests/compare_rewrites.py "$first" "$second" "$third"
