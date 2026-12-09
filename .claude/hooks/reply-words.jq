gsub("```[\\s\\S]*?(```|\\z)"; " ")
| first(match("零|当人").string) // empty
