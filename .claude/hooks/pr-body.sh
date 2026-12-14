#!/usr/bin/env bash
set -uo pipefail

INPUT=$(cat)
HOOKS=$(dirname "$0")
COMMAND=$(jq -r '.tool_input.command // empty' <<<"$INPUT")
if [ "$(jq -r '.tool_name // empty' <<<"$INPUT")" = "Bash" ] && ! [[ "$COMMAND" =~ (^|[[:space:]\;\&\|\(])(gh|git)[[:space:]] ]]; then
  exit 0
fi
TEXT=$(jq -r '[.tool_input.command, .tool_input.body, .tool_input.message] | map(select(type == "string")) | join("\n")' <<<"$INPUT")
FILES=$(jq -Rrs '[scan("(?:=@|--body-file[= ]+|--file[= ]+)[\"'"'"']?([^\"'"'"'\\s;|&]+)") | .[0]] | .[]' <<<"$COMMAND")
while IFS= read -r FILE; do
  if [ -n "$FILE" ] && [ -f "$FILE" ]; then
    TEXT+=$'\n'$(cat "$FILE")
  fi
done <<<"$FILES"

MATCH=$(jq -Rrs -f "$HOOKS/pr-body.jq" <<<"$TEXT")
if [ -n "$MATCH" ]; then
  printf '%s\n' "The text holds ${MATCH}, which CLAUDE.md keeps out of pull requests, issues, comments, and commit messages. Write it again without the attribution, footer, and session lines." >&2
  exit 2
fi
