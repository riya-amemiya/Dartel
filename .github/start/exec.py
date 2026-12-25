import os
import statistics
import sys
import time

rounds = int(sys.argv[1])
sides = [a.split("=", 1) for a in sys.argv[2:]]
times = {name: [] for name, _ in sides}
nothing = os.open("/dev/null", os.O_RDWR)
actions = [(os.POSIX_SPAWN_DUP2, nothing, n) for n in range(3)]
for _ in range(rounds):
    for name, command in sides:
        words = command.split()
        begun = time.perf_counter()
        child = os.posix_spawn(words[0], words, os.environ, file_actions=actions)
        os.waitpid(child, 0)
        times[name].append((time.perf_counter() - begun) * 1000)
for name, _ in sides:
    print(f"{name:14} best {min(times[name]):6.3f} median {statistics.median(times[name]):6.3f} ms", flush=True)
