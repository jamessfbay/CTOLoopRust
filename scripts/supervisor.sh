#!/usr/bin/env bash
# Keep credentials and state separate from the source checkout and PR delivery service.
set -euo pipefail
umask 077
root=$(cd "$(dirname "$0")/.." && pwd -P)
runtime=${CTOLOOP_SUPERVISOR_HOME:-"$root/../CTOLoopRuntime"}
bin=${CTOLOOP_BIN:-"$root/target/release/ctoloop"}
if [[ ${1:-} == init ]]; then
  mkdir -p "$runtime"
  cd "$runtime"
  if [[ -e config.toml || -L config.toml ]]; then
    echo "Existing configuration left untouched: $PWD/config.toml"
    exit 0
  fi
  cp -n "$root/examples/supervisor.toml" config.toml
  echo "Set allowed_user_ids, codex.executable and trusted repositories in $PWD/config.toml"
  exit 0
fi
cd "$runtime"
case ${1:-} in
  check) unset CTOLOOP_TELEGRAM_BOT_TOKEN; set -- supervise --check ;;
  telegram) unset GH_TOKEN GITHUB_TOKEN CTOLOOP_CONTROL_GITHUB_TOKEN ;;
  supervise) unset CTOLOOP_TELEGRAM_BOT_TOKEN ;;
  *) echo "Usage: bash scripts/supervisor.sh init|check|telegram|supervise [--once]" >&2; exit 2 ;;
esac
[[ -x "$bin" ]] || { echo "Run cargo build --locked --release in $root first." >&2; exit 1; }
[[ -f config.toml ]] || { echo "Initialize a dedicated runtime first." >&2; exit 1; }
exec "$bin" --config "$PWD/config.toml" "$@"
