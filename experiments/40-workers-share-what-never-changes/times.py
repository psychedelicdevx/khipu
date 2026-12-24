"""times.py <rounds> <binary,binary,...> <program.kp[:KIND]>...: whole runs, in turn. The first
binary is what the others are compared with, and naming a copy of it shows the noise."""

import os
import statistics
import subprocess
import sys
import time

rounds, binaries, programs = int(sys.argv[1]), sys.argv[2].split(","), sys.argv[3:]
for program in programs:
    path, _, kind = program.partition(":")
    times, answers = {binary: [] for binary in binaries}, set()
    for at in range(rounds + 1):
        turn = at % len(binaries)
        for binary in binaries[turn:] + binaries[:turn]:
            start = time.perf_counter()
            run = subprocess.run([binary, path], capture_output=True, env=dict(os.environ, KIND=kind))
            took = (time.perf_counter() - start) * 1000
            answers.add((run.returncode, run.stdout))
            if at > 0:
                times[binary].append(took)
    assert len(answers) == 1, program
    base = statistics.median(times[binaries[0]])
    parts = [
        f"{statistics.median(values):7.1f} ({min(values):.1f}-{max(values):.1f}) {statistics.median(values) / base:.3f}"
        for values in times.values()
    ]
    print(f"{os.path.basename(program):22} " + "   ".join(parts), flush=True)
