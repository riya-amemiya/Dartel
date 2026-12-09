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
| gsub("(^|[\\s。、!！])は[?？]+"; " ")
| gsub("[?？]{2,}"; " ")
| test("[?？]|説明し[ろて]|教え[ろて]|答え[ろて]|述べ[よろ]")
