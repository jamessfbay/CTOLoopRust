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
  if [[ ! -e .env && ! -L .env ]]; then
    cp -n "$root/examples/telegram.env" .env
    echo "Set CTOLOOP_TELEGRAM_BOT_TOKEN in $PWD/.env"
  fi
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
  telegram)
    unset GH_TOKEN GITHUB_TOKEN CTOLOOP_CONTROL_GITHUB_TOKEN
    # Read one literal value. Never execute .env or pass its other keys to the bot.
    if [[ -z ${CTOLOOP_TELEGRAM_BOT_TOKEN:-} && -f .env && ! -L .env ]]; then
      token_line="^[[:space:]]*(export[[:space:]]+)?CTOLOOP_TELEGRAM_BOT_TOKEN[[:space:]]*=[[:space:]]*([\"']?)([0-9]+:[A-Za-z0-9_-]+)([\"']?)[[:space:]]*$"
      while IFS= read -r line || [[ -n "$line" ]]; do
        if [[ $line =~ $token_line ]] && [[ ${BASH_REMATCH[2]} == "${BASH_REMATCH[4]}" ]]; then
          export CTOLOOP_TELEGRAM_BOT_TOKEN="${BASH_REMATCH[3]}"
          break
        fi
      done < .env
    fi
    if [[ -z ${CTOLOOP_TELEGRAM_BOT_TOKEN:-} ]]; then
      echo "Set CTOLOOP_TELEGRAM_BOT_TOKEN in $PWD/.env or the environment." >&2
      exit 1
    fi
    ;;
  supervise) unset CTOLOOP_TELEGRAM_BOT_TOKEN ;;
  *) echo "Usage: bash scripts/supervisor.sh init|check|telegram|supervise [--once]" >&2; exit 2 ;;
esac
[[ -x "$bin" ]] || { echo "Run cargo build --locked --release in $root first." >&2; exit 1; }
[[ -f config.toml ]] || { echo "Initialize a dedicated runtime first." >&2; exit 1; }
exec "$bin" --config "$PWD/config.toml" "$@"
