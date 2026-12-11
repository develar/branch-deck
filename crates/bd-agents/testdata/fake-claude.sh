#!/bin/bash
# The fake claude of the tests of brd agents (crates/bd-agents/src/test_support.rs, crates/bd-cli/tests/agents.rs)
set -u
ctl=$FAKE_CLAUDE
n=$(( $(cat "$ctl/count" 2>/dev/null || echo 0) + 1 ))
echo "$n" > "$ctl/count"
printf '%s\0' "$@" > "$ctl/args.$n"
pwd > "$ctl/cwd.$n"
sid= ; prompt=
while [ $# -gt 0 ]; do
  case $1 in
    --session-id|--resume) sid=$2; shift 2 ;;
    --name|--model|--effort|--output-format) shift 2 ;;
    -p|--dangerously-skip-permissions|--verbose) shift ;;
    *) prompt=$1; shift ;;
  esac
done
if [ -p "$ctl/hold.$n" ]; then
  echo held > "$ctl/hold.$n"
  read -r _ < "$ctl/release.$n"
fi
if [ -e "$ctl/fail.$n" ]; then echo "failing as asked" >&2; exit "$(cat "$ctl/fail.$n")"; fi
if [ -e "$ctl/signal.$n" ]; then kill -TERM $$; fi
context=$(cat "$ctl/context.$n" 2>/dev/null || echo 1000)
case $prompt in
  *HANDOFF-REQUEST*)
    handoff=${prompt#*write }
    handoff=${handoff%% *}
    [ -e "$ctl/no-handoff" ] || printf 'the handoff of run %s\n' "$n" > "$handoff" ;;
esac
first=$(printf '%s' "$prompt" | head -n 1 | tr -d '"\\')
printf '{"type":"system","subtype":"init","cwd":"%s","session_id":"%s"}\n' "$PWD" "$sid"
printf '{"type":"assistant","message":{"usage":{"input_tokens":%s,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}},"parent_tool_use_id":null,"session_id":"%s"}\n' "$context" "$sid"
printf '{"type":"result","subtype":"success","is_error":false,"result":"done %s: %s\\nsecond line","total_cost_usd":%s.5,"session_id":"%s"}\n' "$n" "$first" "$n" "$sid"
