"""growth.py <runs> <binary,binary,...>

Runs each piece of code at three sizes, each twice the one before, and prints the time of
each, less that of an empty program, and what the last doubling multiplied it by: 2 for work
that grows as its input does, 4 for work that grows with its square."""

import os
import statistics
import subprocess
import sys
import time

TEXT = 'let t = "{part}".repeat(N / {size})\nlet n = 0\n'
PLAIN = TEXT.format(part="abcdefgh", size=8)
WIDE = TEXT.format(part="abcdéfgh", size=8)
LIST = "let xs: list<any> = []\nfor i in range(N) { xs.push(\"${i}\") }\nlet n = 0\n"
RECORDS = "let text = \"{\" + range(N).map(fn(i) { return \"\\\"f${i}\\\":${i}\" }).join(\",\") + \"}\"\nlet a = Json.parse(text)\nlet b = Json.parse(text)\n"

CASES = [
    ("walk text[i], ASCII", 10000, PLAIN + 'for i in range(N) { if t[i] == "h" { n = n + 1 } }'),
    ("walk text[i], not ASCII", 10000, WIDE + 'for i in range(N) { if t[i] == "h" { n = n + 1 } }'),
    ("text[0], N times", 10000, PLAIN + 'for i in range(N) { if t[0] == "a" { n = n + 1 } }'),
    ("walk text.slice(i, i + 1)", 10000, PLAIN + "for i in range(N) { n = n + len(t.slice(i, i + 1)) }"),
    ("text.starts_with, N times", 40000, PLAIN + 'for i in range(N) { if t.starts_with("b") { n = n + 1 } }'),
    ("len(text), N times", 40000, PLAIN + "for i in range(N) { n = n + len(t) }"),
    ("list.slice(0, 1), N times", 5000, LIST + "for i in range(N) { n = n + len(xs.slice(0, 1)) }"),
    ("list.contains(first), N times", 5000, LIST + 'for i in range(N) { if xs.contains("0") { n = n + 1 } }'),
    ("list.remove(0) until empty", 40000, LIST + "for i in range(N) { xs.remove(0) }"),
    ("make two records of N fields", 1000, RECORDS),
    ("compare them 20 times", 1000, RECORDS + "let n = 0\nfor i in range(20) { if a == b { n = n + 1 } }"),
    ("text of a list 50 deep", 20000, LIST + "let deep: any = xs\nfor i in range(50) { deep = [deep] }\nn = len(\"${deep}\")"),
    ("text of the same list flat", 20000, LIST + 'n = len("${xs}")'),
]


def run(binary, source):
    with open("growth.tmp.kp", "w") as file:
        file.write(source + "\n")
    start = time.perf_counter()
    subprocess.run([binary, "growth.tmp.kp"], stdout=subprocess.DEVNULL, check=True)
    return (time.perf_counter() - start) * 1000


def main():
    runs, builds = int(sys.argv[1]), sys.argv[2].split(",")
    empty = {build: statistics.median(run(build, "") for _ in range(9)) for build in builds}
    for name, size, code in CASES:
        times = {(build, step): [] for build in builds for step in (1, 2, 4)}
        for _ in range(runs):
            for build, step in times:
                source = f"let N = {size * step}\n{code}"
                times[build, step].append(run(build, source) - empty[build])
        for build in builds:
            middle = [statistics.median(times[build, step]) for step in (1, 2, 4)]
            shown = " ".join(f"{ms:8.2f}" for ms in middle)
            print(f"{name:30} {size:>6} {os.path.basename(build):8} {shown}  {middle[2] / middle[1]:5.1f}", flush=True)
    os.remove("growth.tmp.kp")


main()
