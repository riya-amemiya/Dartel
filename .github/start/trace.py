import os
import pty
import statistics
import sys
import tempfile
import time

rounds = int(sys.argv[1])
program = sys.argv[2]
sides = [a.split("=", 1) for a in sys.argv[3:]]
home = tempfile.mkdtemp(prefix="t", dir="/tmp")
times = {name: {} for name, _ in sides}
for n in range(rounds + 2):
    for name, binary in sides:
        marks = os.path.join(home, f"m{name}{n}")
        open(marks, "w").close()
        path = os.path.join(home, f"r{name}{n}")
        env = {"HOME": home, "PATH": os.environ["PATH"], "TERM": "xterm", "DARTEL_MARKS": marks}
        begun = time.time_ns()
        pid, fd = pty.fork()
        if pid == 0:
            os.execve(binary, [binary, "record", path, program], env)
        first = None
        while True:
            try:
                data = os.read(fd, 4096)
            except OSError:
                break
            if not data:
                break
            if first is None:
                first = time.time_ns()
        os.waitpid(pid, 0)
        os.close(fd)
        if n >= 2:
            seen = times[name]
            for line in open(marks).read().splitlines() + [f"shown {first}"]:
                mark, at = line.split()
                seen.setdefault(mark, []).append((int(at) - begun) / 1e6)
        time.sleep(0.02)
for name, _ in sides:
    print(name)
    rows = sorted((statistics.median(v), min(v), k) for k, v in times[name].items())
    for middle, best, mark in rows:
        print(f"   {mark:10} best {best:7.3f} median {middle:7.3f}", flush=True)
