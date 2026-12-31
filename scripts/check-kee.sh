#!/usr/bin/env bash
# Standalone native checks. Pass --replay to verify the sibling offline campaign.
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# > 1 )) || [[ $# == 1 && "$1" != --replay ]]; then
  echo "Usage: bash scripts/check-kee.sh [--replay]" >&2
  exit 2
fi

engine=engines/kee-search
upstream=../LLM-KEE/src/bin/kee-search.rs
if [[ -f "$upstream" ]] && ! cmp -s "$upstream" "$engine/src/bin/kee-search.rs"; then
  echo "LLM-KEE and the pinned CTOLoopRust worker differ. Review both sources." >&2
  exit 1
fi
(
  cd "$engine"
  cargo fmt --all -- --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked
  cargo build --release --locked
)
python3 -B -c 'from tools.meta_optimizer import check_worker; check_worker()'
if [[ ${1:-} == --replay ]]; then
  report=tests/fixtures/optimizer-rust.json
  # Compare the frozen report with a new run. Never adopt a newly computed lock.
  lock=$(python3 -B -c 'import json, sys; print(json.load(sys.stdin)["campaign"])' < "$report")
  python3 -B tools/meta_evolution.py --lock "$lock" --check "$report"
  python3 -B tools/search_replay.py --check tests/fixtures/switch-rust.json
  python3 -B -m unittest discover -s tests -p 'test_meta_evolution.py'
  python3 -B -m unittest discover -s tests -p 'test_search*.py'
fi
