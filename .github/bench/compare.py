import subprocess
import sys

base, head, rounds, options = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4:]


def parse(text):
    title = ""
    rows = {}
    for line in text.splitlines():
        if "\t" in line:
            key, value, direction = line.split("\t")
            rows[key] = (float(value), direction == "higher")
        elif " best " in line:
            key, figures = line.split(" best ")
            up = title.endswith("MiB/s")
            unit = "MiB/s" if up else "us"
            rows[" ".join([*key.split(), unit])] = (float(figures.split()[0]), up)
        else:
            title = line
    return title, rows


best = {"base": {}, "head": {}}
higher = {}
for turn in range(rounds):
    sides = [("base", base), ("head", head)]
    if turn % 2:
        sides.reverse()
    for side, path in sides:
        out = subprocess.run([path, *options], check=True, stdout=subprocess.PIPE, text=True).stdout
        title, rows = parse(out)
        if not rows:
            sys.exit(f"{path} printed no result")
        for key, (value, up) in rows.items():
            higher[key] = up
            old = best[side].get(key)
            if old is None or (value > old if up else value < old):
                best[side][key] = value

if title:
    print(f"{title}.")
    print()
print(f"Best of {rounds} runs of each side, run in turn. Speed above 1 means the head is faster.")
print()
print("| Row | base | head | Speed |")
print("| --- | --- | --- | --- |")
for key, up in higher.items():
    old = best["base"].get(key)
    new = best["head"].get(key)
    if old is None or new is None:
        speed = "-"
    else:
        speed = f"{(new / old if up else old / new):.2f}"
    cells = ["-" if v is None else f"{v:.2f}" for v in (old, new)]
    print(f"| {key} | {cells[0]} | {cells[1]} | {speed} |")
