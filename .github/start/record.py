import os
import pty
import statistics
import sys
import tempfile
import time

rounds = int(sys.argv[1])
sides = [a.split("=", 1) for a in sys.argv[2:]]
home = tempfile.mkdtemp(prefix="t", dir="/tmp")


def once(binary, n):
    begun = time.perf_counter()
    pid, fd = pty.fork()
    if pid == 0:
        os.execve(binary, [binary, "record", os.path.join(home, f"r{n}"), "/bin/echo", "x"], {"HOME": home, "PATH": os.environ["PATH"], "TERM": "xterm"})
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


times = {name: [] for name, _ in sides}
count = 0
for n in range(rounds + 2):
    turn = n % len(sides)
    for name, binary in sides[turn:] + sides[:turn]:
        count += 1
        t = once(binary, count)
        if n >= 2:
            times[name].append(t)
        time.sleep(0.01)
for name, _ in sides:
    text = []
    for values in zip(*times[name]):
        quarter, middle, _ = statistics.quantiles(values, n=4)
        text.append(f"best {min(values):6.2f} quarter {quarter:6.2f} median {middle:6.2f}")
    print(f"{name:6} first output {text[0]}   whole run {text[1]}", flush=True)
