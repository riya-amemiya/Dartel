#!/usr/bin/env bash
set -uo pipefail

INPUT=$(cat)
HOOKS=$(cd "$(dirname "$0")" && pwd)
TOOL=$(jq -r '.tool_name // empty' <<<"$INPUT")
CWD=$(jq -r '.cwd // empty' <<<"$INPUT")
[ -n "$CWD" ] && [ -d "$CWD" ] && cd "$CWD"

if [ "$TOOL" = "Bash" ]; then
  COMMAND=$(jq -r '.tool_input.command // empty' <<<"$INPUT")
  if ! printf '%s' "$COMMAND" | awk '/(^|[^[:alnum:]_-])gh[[:space:]].*body/ || /(^|[^[:alnum:]_-])git[[:space:]].*commit/ { found = 1 } END { exit !found }'; then
    exit 0
  fi
  FILES=$(printf '%s\n' "$COMMAND" | awk '{
    for (i = 1; i <= NF; i++) {
      t = $i
      gsub(/^["\047]+|["\047;]+$/, "", t)
      if (prev == "--body-file" || prev == "-F" || prev == "--file") print t
      if (t ~ /^--(body-)?file=/) { sub(/^--(body-)?file=/, "", t); print t }
      if (t ~ /=@/) { sub(/^.*=@/, "", t); print t }
      prev = t
    }
  }')
  TEXT=$COMMAND
  while IFS= read -r FILE; do
    if [ -n "$FILE" ] && [ "$FILE" != "-" ] && [ -f "$FILE" ]; then
      TEXT=$TEXT$'\n'$(cat "$FILE")
    fi
  done <<<"$FILES"
else
  TEXT=$(jq -r '[.tool_input | .. | strings] | join("\n")' <<<"$INPUT")
fi

MATCH=$(jq -L "$HOOKS" -Rrs -f "$HOOKS/body-words.jq" <<<"$TEXT")
if [ -n "$MATCH" ]; then
  printf '%s\n' "The commit message or the pull request text holds the attribution line ${MATCH}, which this repository keeps out of every commit, pull request, issue, comment, and review. Run the command again without that line." >&2
  exit 2
fi
exit 0
