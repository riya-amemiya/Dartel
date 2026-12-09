#!/usr/bin/env bash
set -uo pipefail

INPUT=$(cat)
TEXT=$(jq -r '
  .lastAssistantMessage
  // .last_assistant_message
  // empty
  | if type == "array" then map(select(type=="string") // .text // empty) | join("\n")
    elif type == "object" then (.text // .content // empty)
    else .
    end
' <<<"$INPUT")
TRANSCRIPT=$(jq -r '.transcript_path // empty' <<<"$INPUT")
if [ -z "$TEXT" ] && [ -f "$TRANSCRIPT" ]; then
  TEXT=$(tail -n 50 "$TRANSCRIPT" | jq -Rrs '
    [split("\n")[] | fromjson?]
    | reduce .[] as $r ("";
        if $r.type == "user" and ($r.isMeta | not) then ""
        elif $r.type == "assistant" then
          (($r.message.content // []) | if type == "string" then . else (map(select(.type? == "text") | .text) | join("\n")) end) as $t
          | if ($t | test("\\S")) then $t else . end
        else . end)')
fi

MATCH=$(jq -Rrs -f "$(dirname "$0")/reply-words.jq" <<<"$TEXT")

if [ -n "$MATCH" ]; then
  REASON="The reply holds the word ${MATCH}, which CLAUDE.md keeps out of a reply. Write the reply again without it."
  jq -n --arg reason "$REASON" '{"decision": "block", "reason": $reason}'
  printf '%s\n' "$REASON" >&2
  exit 2
fi
exit 0
