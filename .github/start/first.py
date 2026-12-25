import os
import statistics
import subprocess
import sys
import tempfile
import time


def prepare(binary):
    home = tempfile.mkdtemp(prefix="f", dir="/tmp")
    stamps = os.path.join(home, "stamps")
    os.mkdir(stamps)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("XDG_", "DARTEL"))}
    env["HOME"] = home
    toml = os.path.join(home, "d.toml")
    if sys.platform == "darwin":
        shell = ("/bin/zsh", f"zmodload zsh/datetime; echo $EPOCHREALTIME > {stamps}/$$; exec /bin/sh")
        shell = (shell[0], shell[1])
    else:
        shell = ("/bin/bash", f"echo $EPOCHREALTIME > {stamps}/$$; exec /bin/sh")
    with open(toml, "w") as f:
        f.write(f'[shell]\nprogram = "{shell[0]}"\narguments = ["-c", "{shell[1]}"]\n')
    subprocess.run([binary, "config", "load", toml], env=env, check=True, capture_output=True)
    return env, stamps


def once(binary, env, stamps):
    seen = set(os.listdir(stamps))
    begun = time.time()
    app = subprocess.Popen([binary], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        while True:
            new = set(os.listdir(stamps)) - seen
            if new:
                time.sleep(0.4)
                with open(os.path.join(stamps, new.pop())) as f:
                    return (float(f.read()) - begun) * 1000
            assert time.time() - begun < 20, "no shell"
            time.sleep(0.002)
    finally:
        app.kill()
        app.wait()


rounds = int(sys.argv[1])
sides = [a.split("=", 1) for a in sys.argv[2:]]
state = {name: prepare(binary) for name, binary in sides}
times = {name: [] for name, _ in sides}
for name, binary in sides:
    once(binary, *state[name])
for n in range(rounds):
    for name, binary in sides[n % len(sides):] + sides[:n % len(sides)]:
        times[name].append(once(binary, *state[name]))
for name, _ in sides:
    quarter, middle, _ = statistics.quantiles(times[name], n=4)
    print(f"{name:6} first shell runs best {min(times[name]):7.2f} quarter {quarter:7.2f} median {middle:7.2f} ms", flush=True)
