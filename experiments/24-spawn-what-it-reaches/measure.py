"""measure.py <before> <after> <time|memory> <runs> <program.kp>...

Runs both binaries in turn. `time` gives milliseconds for the whole process.
`memory` gives KB for each of 4000 tasks: the peak with them minus the peak without."""

import os
import statistics
import subprocess
import sys
import time

TASKS = 4000


def run(binary, program, tasks=0):
    env = dict(os.environ, TASKS=str(tasks))
    start = time.perf_counter()
    child = subprocess.Popen(
        [binary, program], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env
    )
    output = child.stdout.read()
    _, status, usage = os.wait4(child.pid, 0)
    if status != 0:
        sys.exit(f"{binary} {program} ended with status {status}")
    return (time.perf_counter() - start) * 1000, usage.ru_maxrss / 1024, output


def main():
    before, after, what, runs = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
    for program in sys.argv[5:]:
        rows = {before: [], after: []}
        outputs = set()
        for at in range(runs + 1):
            for binary in (before, after):
                if what == "time":
                    value, _, output = run(binary, program)
                else:
                    _, full, output = run(binary, program, TASKS)
                    _, empty, _ = run(binary, program, 0)
                    value = (full - empty) / TASKS
                outputs.add(output)
                if at > 0:
                    rows[binary].append(value)
        unit = "ms" if what == "time" else "KB a task"
        for binary, values in rows.items():
            print(
                f"{os.path.basename(program)} {os.path.basename(binary)}: "
                f"{statistics.median(values):.2f} {unit} "
                f"({min(values):.2f} to {max(values):.2f})"
            )
        ratio = statistics.median(rows[before]) / statistics.median(rows[after])
        print(f"  {ratio:.1f} times less, outputs equal: {len(outputs) == 1}", flush=True)


main()
