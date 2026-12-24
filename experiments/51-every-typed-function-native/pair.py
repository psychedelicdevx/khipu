"""pair.py <khipu> <khipu that counts> <khipu, one more pair> <khipu, three more pairs> [program...]

Run from the root of the repository, on a Mac. The last three are built with counts.patch and COUNTS=9, 1 and 3.
The first prints how often a count goes up, by function, instruction and kind of value. The other two take and give
back every count once more and three times more, and half the difference in cycles is what one pair costs."""

import os
import re
import statistics
import subprocess
import sys

from where import E, PROGRAMS


def run(build, program):
    command = ["/usr/bin/time", "-l", build, program]
    return subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, check=True).stderr


def main():
    khipu, counting, one, three = sys.argv[1:5]
    for name in sys.argv[5:] or PROGRAMS:
        program = f"{E}{PROGRAMS[name][0]}/{name}.kp"
        places = [(int(count), place) for count, place in re.findall(r"UP (\d+) (.*)", run(counting, program).split("END")[-2])]
        whole = sum(count for count, _ in places)
        cycles = {build: [] for build in (khipu, one, three)}
        for _ in range(11):
            for build, seen in cycles.items():
                seen.append(int(re.search(r"(\d+)\s+cycles", run(build, program))[1]))
        plain, less, more = (statistics.median(seen) for seen in cycles.values())
        print(f"{name}: {whole / 1e6:.2f}M up, a pair {(more - less) / 2 / whole:.1f} cycles, all {50 * (more - less) / plain:.1f}% of {plain / 1e6:.0f}M cycles")
        for count, place in sorted(places, reverse=True)[: int(os.environ.get("TOP", "0"))]:
            print(f"  {count:10} {place}")


main()
