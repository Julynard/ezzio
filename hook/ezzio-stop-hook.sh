#!/bin/sh
# Ezzio Stop hook. Claude Code runs this when a session stops.
# It appends one JSON line to <config dir>/ezzio/events.jsonl and prints
# nothing, so it adds no tokens and never blocks Claude Code.
{
  dir="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/ezzio"
  mkdir -p "$dir"
  event=$(tr -d '\r\n')
  [ -n "$event" ] || event=null
  printf '{"ts":"%s","event":%s}\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$event" >> "$dir/events.jsonl"
} >/dev/null 2>&1
exit 0
