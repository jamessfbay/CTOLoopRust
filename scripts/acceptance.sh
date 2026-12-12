#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -d .github/workflows ]]; then
  echo "Remove GitHub Actions workflows before local acceptance" >&2
  exit 1
fi
for script in ./*.sh scripts/*.sh tests/fixtures/*; do
  bash -n "$script"
done
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release
cargo test --locked --release
cargo run --locked --release --example durable
target/release/ctoloop --version
