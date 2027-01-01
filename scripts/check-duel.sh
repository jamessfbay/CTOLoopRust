#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d "$PWD/target/duel-build.XXXXXXXX")
export TMPDIR="$work"
(
  cd ../LLM-KEE
  bins=(--bin kee-residual --bin kee-carry --bin kee-rewrite --bin kee-halve --bin kee-selector --bin kee-rule-growth --bin kee-duel)
  rustfmt --edition 2024 --check src/bin/kee-duel.rs
  cargo test --locked --offline --bin kee-duel
  cargo clippy --locked --offline --bin kee-duel -- -D warnings
  cargo build --locked --offline --release "${bins[@]}"
)
"$py" -IB tests/test_duel.py
"$py" -IB tools/duel_trial.py | tee "$work/run.log"
"$py" -IB tests/check_duel.py "$(head -n 1 "$work/run.log")" "$@"
