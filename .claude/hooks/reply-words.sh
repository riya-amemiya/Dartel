#!/usr/bin/env bash
set -uo pipefail

INPUT=$(cat)
HOOKS=$(dirname "$0")
TRANSCRIPT=$(jq -r '.transcript_path // empty' <<<"$INPUT")
if jq -e 'has("last_assistant_message") or has("lastAssistantMessage")' <<<"$INPUT" >/dev/null; then
  TEXT=$(jq -r '
    .lastAssistantMessage
    // .last_assistant_message
    // empty
    | if type == "array" then map(select(type=="string") // .text // empty) | join("\n")
      elif type == "object" then (.text // .content // empty)
      else .
      end
  ' <<<"$INPUT")
elif [ -f "$TRANSCRIPT" ]; then
  TEXT=$(tail -n 50 "$TRANSCRIPT" | jq -Rrs '
    [split("\n")[] | fromjson?]
    | reduce .[] as $r ("";
        if $r.type == "user" and ($r.isMeta | not) then ""
        elif $r.type == "assistant" then
          (($r.message.content // []) | if type == "string" then . else (map(select(.type? == "text") | .text) | join("\n")) end) as $t
          | if ($t | test("\\S")) then $t else . end
        else . end)')
else
  TEXT=""
fi

block() {
  jq -n --arg reason "$1" '{"decision": "block", "reason": $reason}'
  printf '%s\n' "$1" >&2
  exit 2
}

MATCH=$(jq -Rrs -f "$HOOKS/reply-words.jq" <<<"$TEXT")
if [ -n "$MATCH" ]; then
  block "The reply holds the word ${MATCH}, which CLAUDE.md keeps out of a reply. Write the reply again without it."
fi

if [ -f "$TRANSCRIPT" ] && jq -Rrs -e 'test("\\S")' <<<"$TEXT" >/dev/null; then
  ASKED=$(jq -Rn -f "$HOOKS/reply-asked.jq" "$TRANSCRIPT")
  if [ "$ASKED" = "false" ]; then
    block "The last message of the maintainer holds no question and no order to explain, so CLAUDE.md gives this turn no reply text. End the turn with no text."
  fi
fi
exit 0
