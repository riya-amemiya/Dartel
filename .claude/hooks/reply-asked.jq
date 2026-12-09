[inputs | fromjson?
  | select(.type == "user" and (.isMeta | not) and (.isSidechain | not))
  | .message.content
  | if type == "string" then .
    elif type == "array" then (map(select(.type? == "text") | .text) | join("\n"))
    else "" end
  | gsub("<system-reminder>[\\s\\S]*?</system-reminder>"; "")
  | select(test("\\S"))
  | select(startswith("[Request interrupted") | not)
  | select(startswith("This session is being continued") | not)]
| last // ""
| test("[?？]|説明|教え|答え|述べ|報告し|見せ")
