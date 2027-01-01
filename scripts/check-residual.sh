#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
export TMPDIR="$(mktemp -d "$PWD/target/residual-build.XXXXXXXX")"
(
  cd ../LLM-KEE
  rustfmt --edition 2024 --check src/bin/kee-residual.rs
  cargo test --locked --offline --bin kee-residual
  cargo clippy --locked --offline --bin kee-residual -- -D warnings
  cargo build --locked --offline --release --bin kee-residual
)
"$py" -IB tests/test_residual.py
"$py" -IB tools/residual_trial.py | tee "$TMPDIR/residual.log"
folder=$(head -n 1 "$TMPDIR/residual.log")
"$py" -IB ../NOX/tools/operations/residual_review.py "$folder"
"$py" -IB tools/residual_reset.py "$folder"
"$py" -IB tools/residual_stress.py "$folder"
"$py" -IB tests/check_residual.py "$folder"
echo "Development review complete: $folder"
