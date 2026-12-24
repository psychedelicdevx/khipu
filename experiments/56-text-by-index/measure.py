"""measure.py <runs> <build,build,...> <program and its arguments>...

The builds take turns and the first is what the others are compared with. One round before
the first is not counted. Times are whole processes, in milliseconds."""

import statistics
import subprocess
import sys
import time


def main():
    runs, builds = int(sys.argv[1]), sys.argv[2].split(",")
    for command in sys.argv[3:]:
        times, answers = {build: [] for build in builds}, set()
        for at in range(runs + 1):
            turn = at % len(builds)
            for build in builds[turn:] + builds[:turn]:
                start = time.perf_counter()
                run = subprocess.run([build, *command.split()], stdout=subprocess.PIPE, check=True)
                answers.add(run.stdout)
                if at:
                    times[build].append((time.perf_counter() - start) * 1000)
        text = f"{command[-44:]:44}"
        first = statistics.median(times[builds[0]])
        for build in builds:
            side = times[build]
            middle = statistics.median(side)
            text += f" {middle:9.2f} ({min(side):.2f}-{max(side):.2f}) {middle / first:6.3f}"
        print(text, flush=True)
        if len(answers) != 1:
            sys.exit(f"{command} gave different answers")


main()
