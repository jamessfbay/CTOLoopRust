#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$root"
bin="${CTOLOOP_BIN:-$root/target/release/ctoloop}"
cfg="${CTOLOOP_CONFIG:-$root/config.toml}"
exec "$bin" --config "$cfg" auth "$@"
