"""times.py <rounds> <old binary> <new binary> <program.kp[:KIND]>...: whole runs, in turn."""

import os
import statistics
import subprocess
import sys
import time

rounds, binaries, programs = int(sys.argv[1]), sys.argv[2:4], sys.argv[4:]
for program in programs:
    path, _, kind = program.partition(":")
    times, answers = {binary: [] for binary in binaries}, set()
    for at in range(rounds + 1):
        for binary in binaries[:: 1 - 2 * (at % 2)]:
            start = time.perf_counter()
            run = subprocess.run([binary, path], capture_output=True, env=dict(os.environ, KIND=kind))
            took = (time.perf_counter() - start) * 1000
            answers.add((run.returncode, run.stdout))
            if at > 0:
                times[binary].append(took)
    assert len(answers) == 1, program
    old, new = (times[binary] for binary in binaries)
    print(
        f"{os.path.basename(program):22} {statistics.median(old):7.1f} ms ({min(old):.1f}-{max(old):.1f})"
        f"  {statistics.median(new):7.1f} ms ({min(new):.1f}-{max(new):.1f})"
        f"  {statistics.median(new) / statistics.median(old):.3f}",
        flush=True,
    )
