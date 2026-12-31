#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -d .github/workflows ]]; then
  echo "Remove GitHub Actions workflows before local acceptance" >&2
  exit 1
fi
for script in ./*.sh scripts/*.sh tests/fixtures/*; do
  case "$script" in
    *.json) python3 -B -m json.tool "$script" >/dev/null ;;
    *) bash -n "$script" ;;
  esac
done
bash scripts/check-kee.sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release
cargo test --locked --release
cargo run --locked --release --example durable
target/release/ctoloop --version
