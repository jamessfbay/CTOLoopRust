#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$root"
bin="${CTOLOOP_BIN:-$root/target/release/ctoloop}"
cfg="${CTOLOOP_CONFIG:-$root/config.toml}"
pidfile="${CTOLOOP_PID_FILE:-$root/state/ctoloop.pid}"
log="${CTOLOOP_LOG_FILE:-$root/state/ctoloop.log}"
timeout="${CTOLOOP_START_TIMEOUT:-60}"
[[ "$timeout" =~ ^[1-9][0-9]*$ ]] || { echo "Invalid CTOLOOP_START_TIMEOUT" >&2; exit 1; }
mkdir -p "$(dirname "$pidfile")" "$(dirname "$log")"
if [[ -f "$pidfile" ]]; then
  pid="$(<"$pidfile")"
  if [[ "$pid" =~ ^[1-9][0-9]*$ ]] && kill -0 "$pid" 2>/dev/null; then
    echo "Already running ($pid)"
    exit 0
  fi
fi
[[ -x "$bin" && -f "$cfg" ]] || { echo "Missing executable or config" >&2; exit 1; }
ready="$(mktemp "$pidfile.ready.XXXXXX")"
trap 'rm -f -- "$ready"' EXIT
CTOLOOP_READY_FILE="$ready" nohup "$bin" --config "$cfg" watch >>"$log" 2>&1 </dev/null &
pid=$!
echo "$pid" >"$pidfile"
for ((i=0;i<10#$timeout;i++)); do
  sleep 1
  kill -0 "$pid" 2>/dev/null || break
  if [[ -s "$ready" && "$(<"$ready")" == "$pid" ]]; then
    echo "Started CTOLoopRust ($pid)"
    exit 0
  fi
done
if kill -0 "$pid" 2>/dev/null; then
  kill -TERM "$pid"
  echo "CTOLoopRust startup timed out" >&2
else
  rm -f -- "$pidfile"
  echo "CTOLoopRust startup failed" >&2
fi
tail -n 10 "$log" >&2
exit 1
