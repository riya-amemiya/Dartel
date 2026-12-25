import os, pty, statistics, subprocess, sys, tempfile, time

def mux(binary, home, n):
    env = {"HOME": home, "PATH": os.environ["PATH"], "SHELL": "/bin/sh"}
    stamp = os.path.join(home, f"m{n}")
    begun = time.time_ns()
    out = subprocess.run([binary, "mux", "open", "--", f": > {stamp}"], env=env, capture_output=True, text=True)
    assert out.returncode == 0, out.stderr
    done = time.time_ns()
    while not os.path.exists(stamp):
        time.sleep(0.0002)
    return (os.stat(stamp).st_mtime_ns - begun) / 1e6, (done - begun) / 1e6

def stop(binary):
    subprocess.run(["pkill", "-f", f"{binary} mux server"])
    time.sleep(0.1)

def first(binary, home, n):
    fresh = tempfile.mkdtemp(prefix="t", dir="/tmp")
    try:
        return mux(binary, fresh, n)
    finally:
        time.sleep(0.1)
        stop(binary)

rounds = int(sys.argv[1])
sides = [a.split("=", 1) for a in sys.argv[2:]]
homes = {name: tempfile.mkdtemp(prefix="t", dir="/tmp") for name, _ in sides}
for label, run, gap in (("server and pane", first, 0.05), ("another pane", mux, 0.35)):
    times = {name: [] for name, _ in sides}
    for n in range(rounds + 2):
        for name, binary in sides[n % len(sides):] + sides[:n % len(sides)]:
            t = run(binary, homes[name], n)
            if n >= 2:
                times[name].append(t)
            time.sleep(gap)
    for name, _ in sides:
        text = []
        for what, values in zip(("shell command ran", "answered"), zip(*times[name])):
            quarter, middle, _ = statistics.quantiles(values, n=4)
            text.append(f"{what} best {min(values):6.2f} quarter {quarter:6.2f} median {middle:6.2f}")
        print(f"{name:5} {label:15} {'   '.join(text)}", flush=True)
for name, binary in sides:
    stop(binary)
