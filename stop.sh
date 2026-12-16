#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$root"
bin="${CTOLOOP_BIN:-$root/target/release/ctoloop}"
cfg="${CTOLOOP_CONFIG:-$root/config.toml}"
pidfile="${CTOLOOP_PID_FILE:-$root/state/ctoloop.pid}"
timeout="${CTOLOOP_STOP_TIMEOUT:-30}"
unit="${CTOLOOP_SYSTEMD_UNIT:-ctoloop-rust.service}"
if [[ ! "$timeout" =~ ^[0-9]+$ ]]; then
  echo "Invalid CTOLOOP_STOP_TIMEOUT" >&2
  exit 1
fi
if [[ ! -f "$pidfile" ]]; then
  if command -v systemctl >/dev/null 2>&1 && systemctl is-active --quiet -- "$unit" 2>/dev/null; then
    if systemctl stop -- "$unit" || { command -v sudo >/dev/null 2>&1 && sudo -n systemctl stop -- "$unit"; }; then
      exit 0
    fi
    echo "Unable to stop $unit" >&2
    exit 1
  fi
  exit 0
fi
pid="$(<"$pidfile")"
[[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 1
cmd="$(ps -p "$pid" -o command= || true)"
if [[ -n "$cmd" ]]; then
  [[ "$cmd" == "$bin --config $cfg watch" ]] || { echo "PID belongs to a different process" >&2; exit 1; }
  kill -TERM "$pid"
  for ((i=0;i<10#$timeout;i++)); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 1
  done
  if kill -0 "$pid" 2>/dev/null; then echo "Waiting for the active job to finish" >&2; exit 1; fi
fi
rm -f -- "$pidfile"
