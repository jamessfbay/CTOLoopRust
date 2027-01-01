#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
py="${PYTHON:-$PWD/../PERFIT-Bench/.venv/bin/python}"
mkdir -p target
work=$(mktemp -d "$PWD/target/atoms.XXXXXXXX")
echo "Writing profile trial to $work"
export TMPDIR="$work"
(
  cd engines/kee-search
  rustfmt --edition 2024 --check src/bin/kee-atoms.rs
  cargo test --offline --locked --bin kee-atoms
  cargo clippy --offline --locked --bin kee-atoms -- -D warnings
  cargo build --offline --locked --release --bin kee-atoms
)
"$py" -IB tests/test_atoms.py
"$py" -IB tools/atoms_trial.py "$work"
"$py" -IB tests/check_atoms.py "$work"
paired=$(mktemp -d "$PWD/target/paired-atoms.XXXXXXXX")
echo "Writing second search and sensitivity analysis to $paired"
"$py" -IB tools/atoms_pair.py "$work" "$paired"
"$py" -IB tests/check_atoms.py "$work" "$paired"
robust=$(mktemp -d "$PWD/target/robust-atoms.XXXXXXXX")
echo "Writing capped search and final-round blend to $robust"
"$py" -IB tools/atoms_robust.py "$work" "$robust"
"$py" -IB tests/check_atoms.py "$work" "$paired" "$robust"
