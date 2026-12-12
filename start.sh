#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$root"
bin="${CTOLOOP_BIN:-$root/target/release/ctoloop}"
cfg="${CTOLOOP_CONFIG:-$root/config.toml}"
pidfile="${CTOLOOP_PID_FILE:-$root/state/ctoloop.pid}"
log="${CTOLOOP_LOG_FILE:-$root/state/ctoloop.log}"
mkdir -p "$(dirname "$pidfile")" "$(dirname "$log")"
if [[ -f "$pidfile" ]]; then
  pid="$(<"$pidfile")"
  if [[ "$pid" =~ ^[1-9][0-9]*$ ]] && kill -0 "$pid" 2>/dev/null; then
    echo "Already running ($pid)"
    exit 0
  fi
fi
[[ -x "$bin" && -f "$cfg" ]] || { echo "Missing executable or config" >&2; exit 1; }
nohup "$bin" --config "$cfg" watch >>"$log" 2>&1 </dev/null &
pid=$!
echo "$pid" >"$pidfile"
sleep 1
kill -0 "$pid" || { tail -n 10 "$log"; exit 1; }
echo "Started CTOLoopRust ($pid)"
