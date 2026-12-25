import os, pty, statistics, subprocess, sys, tempfile, time

def record(binary, home, n):
    path = os.path.join(home, f"r{n}")
    begun = time.perf_counter()
    pid, fd = pty.fork()
    if pid == 0:
        os.execve(binary, [binary, "record", path, "/bin/echo", "x"], {"HOME": home, "PATH": os.environ["PATH"], "TERM": "xterm"})
    first = None
    while True:
        try:
            data = os.read(fd, 4096)
        except OSError:
            break
        if not data:
            break
        if first is None:
            first = time.perf_counter() - begun
    os.waitpid(pid, 0)
    os.close(fd)
    return first * 1000, (time.perf_counter() - begun) * 1000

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

rounds = int(sys.argv[1])
sides = [a.split("=", 1) for a in sys.argv[2:]]
homes = {name: tempfile.mkdtemp(prefix="t", dir="/tmp") for name, _ in sides}
for label, run, gap in (("mux", mux, 0.35),):
    times = {name: [] for name, _ in sides}
    for n in range(rounds + 2):
        for name, binary in sides[n % len(sides):] + sides[:n % len(sides)]:
            t = run(binary, homes[name], n)
            if n >= 2:
                times[name].append(t)
            time.sleep(gap)
    for name, _ in sides:
        a, b = zip(*times[name])
        what = ("first output", "whole run") if label == "record" else ("shell command ran", "answered")
        print(f"{name:5} {label:6} {what[0]} best {min(a):6.2f} median {statistics.median(a):6.2f}   {what[1]} best {min(b):6.2f} median {statistics.median(b):6.2f}", flush=True)
for name, binary in sides:
    subprocess.run(["pkill", "-f", f"{binary} mux server"])
