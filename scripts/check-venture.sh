#!/usr/bin/env bash
# Local status study. Acquire missing public archives only, unless explicitly offline.
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# > 1 )) || [[ $# == 1 && "$1" != --offline && "$1" != --refresh ]]; then
  echo 'Usage: bash scripts/check-venture.sh [--offline | --refresh]' >&2
  exit 2
fi
(
  cd ../LLM-KEE
  cargo test --locked --offline --bin kee-venture
  cargo build --locked --offline --release --bin kee-venture
)
python3 -I -B -m unittest discover -s ../BI/scripts -p 'test_*offline_bi*.py'
python3 -I -B -m unittest discover -s ../PERFIT-Bench -p test_venture_data.py
python3 -I -B -m unittest discover -s tests -p test_venture_study.py
python3 -I -B tools/venture_study.py --check tests/fixtures/venture-rust.json "$@"
