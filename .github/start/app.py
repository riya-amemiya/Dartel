import os, subprocess, sys, tempfile, time, statistics

def once(binary, rounds, lines):
    home = tempfile.mkdtemp(prefix="d", dir="/tmp")
    stamps = os.path.join(home, "stamps")
    os.mkdir(stamps)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("XDG_", "DARTEL"))}
    env["HOME"] = home
    toml = os.path.join(home, "d.toml")
    with open(toml, "w") as f:
        f.write(f'''[control]
enabled = true
[scrollback]
lines = 1000000
[shell]
program = "/bin/sh"
arguments = ["-c", ": > {stamps}/$$; exec /bin/sh"]
''')
    subprocess.run([binary, "config", "load", toml], env=env, check=True)
    app = subprocess.Popen([binary], env=env)
    try:
        deadline = time.time() + 30
        while not os.listdir(stamps):
            assert app.poll() is None and time.time() < deadline, "no first shell"
            time.sleep(0.01)
        time.sleep(2)
        if lines:
            subprocess.run([binary, "open", "--", f"seq 1 {lines}"], env=env, check=True, stdout=subprocess.DEVNULL)
            time.sleep(6)
        rss = int(subprocess.run(["ps", "-o", "rss=", "-p", str(app.pid)], capture_output=True, text=True).stdout) // 1024
        seen = set(os.listdir(stamps))
        opens, starts = [], []
        for _ in range(rounds):
            begun = time.time_ns()
            tab = subprocess.run([binary, "open"], env=env, check=True, capture_output=True, text=True).stdout.strip()
            answered = time.time_ns()
            while not (new := set(os.listdir(stamps)) - seen):
                time.sleep(0.0002)
            seen |= new
            started = os.stat(os.path.join(stamps, new.pop())).st_mtime_ns
            opens.append((answered - begun) / 1e6)
            starts.append((started - begun) / 1e6)
            time.sleep(0.2)
            subprocess.run([binary, "close", tab], env=env, check=True)
            time.sleep(0.2)
        return rss, opens, starts
    finally:
        app.kill()
        app.wait()

rounds = int(sys.argv[1])
sides = [a.split("=", 1) for a in sys.argv[2:]]
for lines in (0, 1000000):
    for repeat in range(2):
        for name, binary in sides:
            rss, opens, starts = once(binary, rounds, lines)
            print(f"{name:6} {rss:5} MiB  open answered best {min(opens):7.2f} median {statistics.median(opens):7.2f}   shell runs best {min(starts):7.2f} median {statistics.median(starts):7.2f}", flush=True)
