"""measure.py audit <runs> <binary,binary> <chars:items>...
measure.py programs <runs> <binary,binary> <program.kp>...
measure.py suite <runs> <binary,binary>

Two builds take turns, the first is what the other is compared with. One round before the
first is not counted. In every table a ratio over 1 says the second build is faster."""

import json
import os
import statistics
import subprocess
import sys
import time


def spread(values):
    return f"{statistics.median(values):.2f} ({min(values):.2f}-{max(values):.2f})"


def line(name, before, after):
    ratio = statistics.median(before) / statistics.median(after)
    slower = "  SLOWER" if statistics.median(after) > max(before) else ""
    print(f"{name:34} {spread(before):>34} {spread(after):>34} {ratio:6.2f}{slower}", flush=True)
    return ratio


def rounds(runs, builds, once):
    rows = {build: [] for build in builds}
    for at in range(runs + 1):
        for build in builds if at % 2 else reversed(builds):
            row = once(build)
            if at:
                rows[build].append(row)
    return [rows[build] for build in builds]


def audit(runs, builds, sizes):
    def once(build):
        subprocess.run([build, "audit.out", *sizes], stdout=subprocess.DEVNULL, check=True)
        with open("audit.out") as file:
            return [row.rstrip("\n").split("\t") for row in file]

    before, after = rounds(runs, builds, once)
    ratios = {}
    for at, (name, size, least, made, bytes_, _) in enumerate(before[0]):
        now = after[0][at]
        counts = f"{least:>6} {made:>6} {now[3]:>6} {bytes_:>9} {now[4]:>9} "
        nanos = [[float(run[at][5]) for run in side] for side in (before, after)]
        ratio = line(counts + f"{size:>6} {name:26}", *nanos)
        ratios[name, size] = (ratio, int(made) > int(least))
    copying = {name for (name, _), (_, copies) in ratios.items() if copies}
    print(len(copying), "copy without need:", ", ".join(sorted(copying)))
    for size in dict.fromkeys(size for _, size in ratios):
        found = [ratio for (name, at), (ratio, _) in ratios.items() if at == size and name in copying]
        print(f"median of the ratios at {size}: {statistics.median(found):.3f}")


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
