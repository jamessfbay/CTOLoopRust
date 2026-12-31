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
  sessions|stats)
    [[ $# == 2 && $2 =~ ^[1-9][0-9]*$ ]] || { echo "Usage: bash scripts/supervisor.sh $1 ISSUE_NUMBER" >&2; exit 2; }
    command -v jq >/dev/null || { echo "Install jq to read the issue journal." >&2; exit 1; }
    shopt -s nullglob
    journals=("logs/issues/$2/"*.jsonl)
    (( ${#journals[@]} )) || { echo "No local journal for issue #$2" >&2; exit 1; }
    if [[ $1 == stats ]]; then
      printf 'ATTEMPT\tTURNS\tINPUT\tCACHED_INPUT\tOUTPUT\tEXIT_CODES\tNONZERO\tWARNINGS\n'
      jq -Rn -r '
        reduce (inputs | fromjson? | select(.event != "history.snapshot")) as $e
          ({}; .[$e.attempt|tostring] |= (
            . // [0,0,0,0,0,0,0] |
            if $e.event=="turn.completed" and ($e.details.input_tokens|type)=="number" then
              .[0]+=1 | .[1]+=$e.details.input_tokens | .[2]+=($e.details.cached_input_tokens//0) | .[3]+=($e.details.output_tokens//0)
            elif ($e.event=="item.completed" or $e.event=="item.failed") and $e.details.exit_code!=null then
              .[4]+=1 | if $e.details.exit_code!=0 then .[5]+=1 else . end
            elif ($e.event|startswith("activity.")) then .[6]+=1 else . end
          )) | to_entries | sort_by(.key|tonumber)[] | [.key,.value[]] | @tsv' "${journals[@]}"
      exit 0
    fi
    home=${CODEX_HOME:-"$HOME/.codex"}
    printf 'TURN\tATTEMPT\tROLE\tTHREAD\tROLLOUT\n'
    # Read the sanitized journal only. A rollout can contain private source and tool output.
    jq -Rr 'fromjson? | select(.event=="thread.started") |
      [.turn_id,.attempt,.role,.details.thread_id] | @tsv' "${journals[@]}" |
      sort -nu | while IFS=$'\t' read -r turn attempt role thread; do
        [[ $thread =~ ^[0-9a-fA-F-]{36}$ ]] || continue
        paths=("$home"/sessions/*/*/*/rollout-*-"$thread".jsonl)
        printf '%s\t%s\t%s\t%s\t%s\n' "$turn" "$attempt" "$role" "$thread" "${paths[0]:-not found}"
      done
    exit 0
    ;;
  logs)
    [[ $# == 2 && $2 =~ ^[1-9][0-9]*$ ]] || { echo "Usage: bash scripts/supervisor.sh logs ISSUE_NUMBER" >&2; exit 2; }
    timeline="logs/issues/$2/timeline.log"
    if [[ ! -e "$timeline" ]]; then
      # An older supervisor can finish its current work before upgrading.
      command -v sqlite3 >/dev/null || { echo "No timeline yet; install sqlite3 for the legacy view." >&2; exit 1; }
      db=state/runs.sqlite3
      issue=$2
      [[ $(sqlite3 -readonly "$db" "SELECT count(*) FROM missions WHERE issue=$issue") == 1 ]] || { echo "Unknown local issue #$issue" >&2; exit 1; }
      echo "Issue #$issue: following SQLite turn status until the journal is available (UTC)."
      echo 'mission|round|attempt|role|status|started|finished'
      last=0
      pending=
      while [[ ! -e "$timeline" ]]; do
        snapshot=$(sqlite3 -readonly -cmd ".timeout 3000" "$db" "
          SELECT * FROM (
            SELECT t.id, m.state, t.round, t.attempt, t.role, t.state, t.started, t.finished
            FROM missions m JOIN mission_turns t ON t.mission=m.id
            WHERE m.issue=$issue AND (t.id>$last OR t.id IN (0$pending))
            ORDER BY t.id DESC LIMIT 40
          ) ORDER BY id;")
        pending=
        while IFS='|' read -r turn state round attempt role status started finished; do
          [[ "$turn" =~ ^[0-9]+$ ]] || continue
          if ((turn > last)) || [[ "$status" != running ]]; then
            echo "$state|$round|$attempt|$role|$status|$started|$finished"
          fi
          if ((turn > last)); then last=$turn; fi
          if [[ "$status" == running ]]; then pending+=",$turn"; fi
        done <<< "$snapshot"
        sleep 2
      done
    fi
    [[ -f "$timeline" && ! -L "$timeline" ]] || { echo "Invalid issue timeline" >&2; exit 1; }
    exec tail -n 40 -f "$timeline"
    ;;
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
  *) echo "Usage: bash scripts/supervisor.sh init|check|telegram|supervise [--once]|logs ISSUE_NUMBER|sessions ISSUE_NUMBER|stats ISSUE_NUMBER" >&2; exit 2 ;;
esac
[[ -x "$bin" ]] || { echo "Run cargo build --locked --release in $root first." >&2; exit 1; }
[[ -f config.toml ]] || { echo "Initialize a dedicated runtime first." >&2; exit 1; }
exec "$bin" --config "$PWD/config.toml" "$@"
