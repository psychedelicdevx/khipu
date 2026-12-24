"""measure.py <runs> <khipu,khipu,...> <hand> [program...]

Run from the root of the repository. Runs each program in turn with each build, with a copy of the first,
and by hand. A ratio says how many times faster than the first build; the last column how many times faster
than each build the program by hand is, with the start-up of that build added to it."""

import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

E = "experiments/"
PROGRAMS = {
    "page": "43-builtins-read-in-place",
    "slugs": "43-builtins-read-in-place",
    "table": "43-builtins-read-in-place",
    "words": "28-eight-byte-values",
    "json": "28-eight-byte-values",
    "inventory": "28-eight-byte-values",
    "tree": "28-eight-byte-values",
    "handler": "51-every-typed-function-native",
}


def spread(values):
    return f"{statistics.median(values):.1f} ({min(values):.1f} to {max(values):.1f})"


def timed(command):
    start = time.perf_counter()
    out = subprocess.run(command, stdout=subprocess.PIPE, check=True).stdout
    return (time.perf_counter() - start) * 1000, out


def rounds(runs, ways, same=True):
    rows, answers = [[] for _ in ways], set()
    for turn in range(runs + 1):
        for at in range(len(ways)):
            way = (at + turn) % len(ways)
            took, out = timed(ways[way])
            answers.add(out)
            if turn:
                rows[way].append(took)
    if same and len(answers) != 1:
        sys.exit(f"{ways[0]} gave different answers")
    return rows


def main():
    runs, builds, hand = int(sys.argv[1]), sys.argv[2].split(","), sys.argv[3]
    again = tempfile.mkdtemp() + "/khipu"
    shutil.copy(builds[0], again)
    builds.insert(1, again)
    empty = [statistics.median(row) for row in rounds(runs, [[build, "benchmarks/startup/empty.kp"] for build in builds] + [[hand]], False)]
    print("start-up", [round(value, 1) for value in empty])
    faster, left = [], []
    for name in sys.argv[4:] or PROGRAMS:
        rows = rounds(runs, [[build, f"{E}{PROGRAMS[name]}/{name}.kp"] for build in builds] + [[hand, name]])
        middle = [statistics.median(row) for row in rows]
        faster.append([middle[0] / value for value in middle[:-1]])
        left.append([value / (middle[-1] - empty[-1] + start) for value, start in zip(middle[:-1], empty)])
        cells = [f"{spread(row)} {ratio:.2f}" for row, ratio in zip(rows, faster[-1])]
        print(f"{name:10}", " | ".join(cells), "| by hand", spread(rows[-1]), " ".join(f"{ratio:.2f}" for ratio in left[-1]), flush=True)
    print("median    ", *(f"{statistics.median(side):.2f}" for side in zip(*faster)), "| by hand", *(f"{statistics.median(side):.2f}" for side in zip(*left)))


main()
