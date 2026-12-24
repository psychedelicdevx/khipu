"""measure.py audit <runs> <binary,binary,...> <chars:items>...
measure.py programs <runs> <binary,binary,...> <program.kp>...
measure.py suite <runs> <binary,binary,...>

The builds take turns, and the first is what the others are compared with. Give a copy of
the first as well, to see how far two equal builds lie apart. One round before the first is
not counted. A ratio over 1 says a build is faster than the first."""

import json
import os
import statistics
import subprocess
import sys
import time


def spread(values):
    return f"{statistics.median(values):.2f} ({min(values):.2f}-{max(values):.2f})"


def line(name, first, *others):
    text = f"{name:22} {spread(first):>30}"
    ratios = []
    for other in others:
        ratios.append(statistics.median(first) / statistics.median(other))
        slower = "!" if statistics.median(other) > max(first) else " "
        text += f" {spread(other):>30} {ratios[-1]:6.2f}{slower}"
    print(text, flush=True)
    return ratios


def rounds(runs, builds, once):
    rows = {build: [] for build in builds}
    for at in range(runs + 1):
        turn = at % len(builds)
        for build in builds[turn:] + builds[:turn]:
            row = once(build)
            if at:
                rows[build].append(row)
    return [rows[build] for build in builds]


def audit(runs, builds, sizes):
    def once(build):
        subprocess.run([build, "audit.out", *sizes], stdout=subprocess.DEVNULL, check=True)
        with open("audit.out") as file:
            return [row.rstrip("\n").split("\t") for row in file]

    sides = rounds(runs, builds, once)
    ratios = {}
    for at, (name, size, least, *_) in enumerate(sides[0][0]):
        made = [int(side[0][at][3]) for side in sides]
        size_of = [side[0][at][4] for side in sides]
        nanos = [[float(run[at][5]) for run in side] for side in sides]
        print(f"{size:>6} {name:26} least {least:>6} made {made} bytes {size_of}")
        ratios[name, size] = (line("", *nanos), made[0] > int(least))
    copying = {name for (name, _), (_, copies) in ratios.items() if copies}
    print(len(copying), "copy without need:", ", ".join(sorted(copying)))
    for size in dict.fromkeys(size for _, size in ratios):
        found = [ratio for (name, at), (ratio, _) in ratios.items() if at == size and name in copying]
        middle = [round(statistics.median(side), 3) for side in zip(*found)]
        print(f"median of the ratios at {size}: {middle}")


def programs(runs, builds, commands):
    for name, words in commands:
        answers = set()

        def once(build):
            start = time.perf_counter()
            answers.add(subprocess.run([build, *words], stdout=subprocess.PIPE, check=True).stdout)
            return (time.perf_counter() - start) * 1000

        line(name, *rounds(runs, builds, once))
        if len(answers) != 1:
            sys.exit(f"{name} gave different answers")


def suite():
    with open("benchmarks/suite.json") as file:
        for entry in json.load(file)["benchmarks"]:
            path = f"benchmarks/{entry['path']}.kp"
            with open(path) as program:
                source = program.read()
            sized = f"suite-{entry['name']}.tmp.kp"
            first, rest = source.split("\n", 1)
            if first.startswith("let N = "):
                source = f"let N = {entry['sustained']}\n{rest}"
            with open(sized, "w") as program:
                program.write(source)
            yield entry["name"], [sized]


def main():
    what, runs, builds = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(",")
    if what == "audit":
        audit(runs, builds, sys.argv[4:])
    elif what == "programs":
        programs(runs, builds, [(os.path.basename(path), [path]) for path in sys.argv[4:]])
    else:
        commands = list(suite())
        programs(runs, builds, commands)
        for _, [path] in commands:
            os.remove(path)


main()
