"""work.py <runs> <khipu> <khipu>... [-- program...]    A build can be followed by @ and a value for PARTS.

Run from the root of the repository, on a Mac. Prints the instructions and cycles of the processor for each build, in
turn, and how many times fewer they are than those of the first one."""

import os
import re
import statistics
import subprocess
import sys

from counts import EIGHT

at = sys.argv.index("--") if "--" in sys.argv else len(sys.argv)
runs, builds, chosen = int(sys.argv[1]), sys.argv[2:at], sys.argv[at + 1 :] or EIGHT
for name in chosen:
    seen, answers = {build: [] for build in builds}, set()
    for turn in range(runs):
        for build in builds[turn % len(builds) :] + builds[: turn % len(builds)]:
            done = subprocess.run(["/usr/bin/time", "-l", build.split("@")[0], EIGHT.get(name, name)], capture_output=True, text=True, check=True, env=os.environ | {"PARTS": build.partition("@")[2]})
            answers.add(done.stdout)
            seen[build].append([int(re.search(rf"(\d+)\s+{what}", done.stderr)[1]) / 1e6 for what in ("instructions retired", "cycles elapsed")])
    rows = [[statistics.median(column) for column in zip(*seen[build])] for build in builds]
    cells = [f"{work:7.0f} {rows[0][0] / work:.2f} {cycles:6.0f} {rows[0][1] / cycles:.2f}" for work, cycles in rows]
    print(f"{name:10}", " | ".join(cells), "" if len(answers) == 1 else "DIFFERENT ANSWERS", flush=True)
