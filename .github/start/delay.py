import collections
import re
import shlex
import subprocess
import sys

line = [l for l in open(sys.argv[1]) if "-o" in l and "-arch" in l][-1]
words = shlex.split(line)
words = words[words.index("cc"):]
words[words.index("-o") + 1] = "delayed"
out = []
rest = iter(words)
for word in rest:
    if word == "-framework":
        name = next(rest)
        out += [f"-Wl,-delay_framework,{name}"] if name != "CoreFoundation" else ["-framework", name]
    else:
        out.append(word)
done = subprocess.run(out, capture_output=True, text=True)
print(done.returncode, len(done.stderr))
users = collections.defaultdict(set)
for symbol, user in re.findall(r"use of '([^']+)' in '([^']+)'", done.stderr):
    users[user].add(symbol)
for user, symbols in users.items():
    print(user, len(symbols), sorted(symbols)[:12])
print("\n".join(l[:200] for l in done.stderr.splitlines() if "use of" not in l)[:3000])
