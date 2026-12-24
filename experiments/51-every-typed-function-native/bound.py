"""bound.py <khipu> <khipu with native code> [program...]

Run from the root of the repository, on a Mac. Compares the processor cycles of both builds, start-up and
compiling included, and samples a longer run of each to see how much of it is the loop of the interpreter. From
that it says what the second build could reach if that loop took no time, and what the first could."""

import collections
import os
import re
import statistics
import subprocess
import sys
import tempfile

from where import E, PROGRAMS

GROUPS = [
    ("interpreter", r"Vm7execute|7execute"),
    ("native code and its helpers", r"\?\?\?|8baseline"),
    ("allocator", r"xzm|malloc|_free|bzero|madvise|tlv"),
    ("references counted and dropped", r"drop_glue|5clone|Drop"),
    ("memory copied and compared", r"platform_mem"),
    ("JSON", r"serde_json|float_parse|json"),
]
WAITS = r"ulock|semaphore|kevent|psynch|__workq"


def cycles(build, program):
    text = subprocess.run(["/usr/bin/time", "-l", build, program], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True).stderr
    return int(re.search(r"(\d+)\s+cycles", text)[1])


def shares(build, program, folder):
    out = f"{folder}/sample.txt"
    run = subprocess.Popen([build, program], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.run(["sample", str(run.pid), "3", "1", "-mayDie", "-file", out], capture_output=True)
    run.kill()
    run.wait()
    with open(out) as file:
        text = file.read()
    counts = collections.Counter()
    for line in text[text.index("Sort by top of stack"):text.index("Binary Images")].splitlines()[1:]:
        found = re.match(r"\s+(.*?)\s+(\d+)$", line)
        if found and not re.search(WAITS, found[1]):
            group = next((name for name, names in GROUPS if re.search(names, found[1])), "built-ins and the rest")
            counts[group] += int(found[2])
    whole = sum(counts.values())
    return {group: count / whole for group, count in counts.most_common()}


def main():
    builds = [os.path.abspath(build) for build in sys.argv[1:3]]
    folder = tempfile.mkdtemp()
    columns = []
    for name in sys.argv[3:] or PROGRAMS:
        where, few, many = PROGRAMS[name]
        program = f"{E}{where}/{name}.kp"
        with open(program) as file:
            text = file.read()
        turns = int(re.search(r"\d+", many)[0]) * 3
        with open(f"{folder}/{name}.kp", "w") as file:
            file.write(text.replace(few, f"range({turns})"))
        rows = [[cycles(build, program) for build in builds] for _ in range(9)]
        before, after = map(statistics.median, zip(*rows))
        first, second = (shares(build, f"{folder}/{name}.kp", folder) for build in builds)
        columns.append([before / after, before / after / (1 - second.get("interpreter", 0)), 1 / (1 - first.get("interpreter", 0))])
        print(f"{name:10}", " ".join(f"{value:.2f}" for value in columns[-1]))
        for shown in (first, second):
            print("   ", ", ".join(f"{group} {100 * share:.0f}%" for group, share in shown.items()), flush=True)
    print("median    ", " ".join(f"{statistics.median(column):.2f}" for column in zip(*columns)))


main()
