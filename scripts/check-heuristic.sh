#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d "$PWD/target/heuristic-build.XXXXXXXX")
export TMPDIR="$work"
(
  cd ../LLM-KEE
  bins=(--bin kee-residual --bin kee-carry --bin kee-rewrite --bin kee-halve --bin kee-selector)
  rustfmt --edition 2024 --check src/bin/kee-selector.rs
  cargo test --locked --offline --bin kee-selector
  cargo clippy --locked --offline --bin kee-selector -- -D warnings
  cargo build --locked --offline --release "${bins[@]}"
)
"$py" -IB tests/test_heuristic.py
"$py" -IB tools/heuristic_trial.py | tee "$work/run.log"
"$py" -IB tests/check_heuristic.py "$(head -n 1 "$work/run.log")" "$@"
