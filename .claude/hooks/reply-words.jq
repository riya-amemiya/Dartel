gsub("```[\\s\\S]*?```"; " ")
| first(match("零|当人").string) // empty
