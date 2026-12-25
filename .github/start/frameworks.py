import os
import re
import subprocess
import sys

listed = subprocess.run(["otool", "-L", sys.argv[1]], capture_output=True, text=True).stdout
names = re.findall(r"/(\w+)\.framework/", listed)
names = list(dict.fromkeys(names))
print(names, flush=True)
os.makedirs("tiny", exist_ok=True)


def build(label, chosen):
    target = os.path.abspath(f"tiny/{label}")
    flags = [f"-Wl,-needed_framework,{name}" for name in chosen]
    done = subprocess.run(["cc", "-O2", sys.argv[2], "-o", target, *flags], capture_output=True, text=True)
    if done.returncode:
        print(label, done.stderr[-300:], flush=True)
        return []
    return [f"{label}={target}"]


sides = build("none", [])
for name in names:
    sides += build(name, [name])
sides += build("all", names)
sides += build("AppKitMetal", ["AppKit", "Metal", "QuartzCore"])
script = os.path.join(os.path.dirname(os.path.abspath(__file__)), "exec.py")
subprocess.run([sys.executable, script, "60", *sides], check=True)
