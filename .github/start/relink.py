import os
import shlex
import shutil
import subprocess
import sys

line = [l for l in open(sys.argv[1]) if "-o" in l and "-arch" in l][-1]
words = shlex.split(line)
words = words[words.index("cc"):]
print([w for w in words if not w.endswith((".o", ".rlib"))], flush=True)
helper = sys.argv[2]
KEEP = {"CoreFoundation", "Foundation"}


def delayed(words, names=None):
    out = []
    rest = iter(words)
    for word in rest:
        if word == "-framework":
            name = next(rest)
            if name not in KEEP and (names is None or name in names):
                out.append(f"-Wl,-delay_framework,{name}")
            else:
                out += ["-framework", name]
        else:
            out.append(word)
    return out


variants = {
    "same": words,
    "strip": words + ["-Wl,-dead_strip_dylibs"],
    "delay": delayed(words),
    "both": delayed(words) + ["-Wl,-dead_strip_dylibs"],
}
for name, command in variants.items():
    folder = os.path.abspath(os.path.join("links", name))
    os.makedirs(folder, exist_ok=True)
    target = os.path.join(folder, "dartel")
    command = list(command)
    command[command.index("-o") + 1] = target
    done = subprocess.run(command, capture_output=True, text=True)
    print(name, done.returncode, done.stderr[-1500:], flush=True)
    if done.returncode == 0:
        shutil.copy(helper, os.path.join(folder, "dartel-start"))
        print(subprocess.run(["otool", "-L", target], capture_output=True, text=True).stdout, flush=True)
        shown = subprocess.run([target, "--help"], capture_output=True, text=True)
        print(name, "help", shown.returncode, len(shown.stdout), shown.stderr[-500:], flush=True)
