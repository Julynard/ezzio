#!/bin/sh
# Ezzio status line wrapper. Claude Code runs it as the status line command:
#   sh ".../ezzio-statusline.sh" '<your own status line command>'
# It saves the status line JSON (model, context, plan limits) for Ezzio to
# <config dir>/ezzio/statusline/<session id>.json, then runs your own command
# with the same input and passes its output through unchanged. With no command
# of your own it prints nothing. Saving never fails visibly.
input=$(cat)
{
  dir="${CLAUDE_CONFIG_DIR:-$HOME/.claude}/ezzio/statusline"
  id=$(printf '%s' "$input" | tr -d '\n' | sed -n 's/.*"session_id"[[:space:]]*:[[:space:]]*"\([A-Za-z0-9-]*\)".*/\1/p')
  if [ -n "$id" ]; then
    mkdir -p "$dir"
    printf '%s' "$input" > "$dir/.$id.json.tmp" && mv -f "$dir/.$id.json.tmp" "$dir/$id.json"
  fi
} >/dev/null 2>&1
if [ -n "$1" ]; then
  printf '%s' "$input" | sh -c "$1"
fi
