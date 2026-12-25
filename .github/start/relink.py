import os
import shlex
import subprocess
import sys

line = [l for l in open(sys.argv[1]) if "-o" in l and "-arch" in l][-1]
words = shlex.split(line)
words = words[words.index("cc"):]
STRIP = "-Wl,-dead_strip_dylibs"
variants = {
    "same": ([], None),
    "chained": (["-Wl,-fixup_chains"], None),
    "min12": (["-mmacosx-version-min=12.0"], None),
    "min13": (["-mmacosx-version-min=13.0"], None),
    "min15": (["-mmacosx-version-min=15.0"], None),
    "min26": (["-mmacosx-version-min=26.0"], None),
    "min15strip": (["-mmacosx-version-min=15.0", STRIP], None),
}


def show(*command):
    done = subprocess.run(command, capture_output=True, text=True)
    return (done.stdout + done.stderr).strip()


for name, (extra, sign) in variants.items():
    folder = os.path.abspath(os.path.join("links", name))
    os.makedirs(folder, exist_ok=True)
    target = os.path.join(folder, "dartel")
    command = words + extra
    command[command.index("-o") + 1] = target
    done = subprocess.run(command, capture_output=True, text=True)
    print("==", name, done.returncode, done.stderr[-600:], flush=True)
    if done.returncode:
        continue
    if sign:
        print(show("codesign", "-f", "-s", "-", *sign, target))
    print(os.path.getsize(target), " ".join(l for l in show("codesign", "-dvvv", target).splitlines() if "CodeDirectory" in l or "Page" in l))
    print([l.strip() for l in show("otool", "-l", target).splitlines() if "FIXUPS" in l or "DYLD_INFO" in l or "minos" in l])
    if name == "same":
        print("fixups", len(show("dyld_info", "-fixups", target).splitlines()))
        print("initializers", show("dyld_info", "-inits", target)[:1500], flush=True)
sides = [f"{name}={os.path.abspath('links/' + name)}/dartel start-in-pty" for name in variants if os.path.exists(f"links/{name}/dartel")]
names = ["Carbon", "AppKit", "QuartzCore", "CoreGraphics", "Metal", "Foundation", "CoreFoundation", "ApplicationServices", "CoreVideo", "ColorSync", "CoreServices"]
open("empty.c", "w").write("int main(void){return 0;}")
open("large.c", "w").write("static const char bytes[16 << 20] = {1};\nstatic const char *volatile kept = bytes;\nint main(void){return kept[0] == 0;}")
for source in ("empty", "large"):
    target = os.path.abspath(source)
    subprocess.run(["cc", "-O2", source + ".c", "-o", target, *[f"-Wl,-needed_framework,{n}" for n in names]], check=True)
    sides.append(f"{source}={target}")
script = os.path.join(os.path.dirname(os.path.abspath(__file__)), "exec.py")
for _ in range(2):
    subprocess.run([sys.executable, script, "200", *sides], check=True)
