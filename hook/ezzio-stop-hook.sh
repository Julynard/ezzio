#!/bin/sh
# Ezzio Stop hook. Claude Code runs this when a session stops. It appends the
# hook input as one JSON line to <config dir>/ezzio/events.jsonl and never
# fails or prints, so it cannot get in Claude Code's way.
# The reply text (last_assistant_message) is replaced by null: Ezzio does not
# need it, and it keeps every line small.
{
  dir="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/ezzio"
  mkdir -p "$dir"
  event=$(tr -d '\r\n' | sed -E 's/"last_assistant_message":"([^"\\]|\\.)*"/"last_assistant_message":null/')
  [ -n "$event" ] || event=null
  line=$(printf '{"ts":"%s","event":%s}' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$event")
  if command -v flock >/dev/null 2>&1; then
    (
      flock 9
      printf '%s\n' "$line" >> "$dir/events.jsonl"
    ) 9>>"$dir/events.lock"
  else
    printf '%s\n' "$line" >> "$dir/events.jsonl"
  fi
} >/dev/null 2>&1
exit 0
