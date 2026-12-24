import os
import subprocess
import sys
import time

runs, names, programs = int(sys.argv[1]), sys.argv[2].split(","), sys.argv[3:]
taken = {}


def lines(khipu, program):
    begun = time.perf_counter()
    with subprocess.Popen([khipu, program], stdout=subprocess.PIPE) as process:
        for line in process.stdout:
            now = time.perf_counter()
            if line != b"begin\n":
                yield line.decode().strip(), (now - begun) * 1e3
            begun = time.perf_counter()


for _ in range(runs):
    for program in programs:
        for name in names:
            for label, spent in lines(os.path.join(os.environ["T"], f"khipu-{name}"), program):
                taken.setdefault(label, {}).setdefault(name, []).append(spent)
for label, row in taken.items():
    cells = [f"{name} {sorted(v)[len(v) // 2]:8.2f} ({min(v):.2f}-{max(v):.2f})" for name, v in row.items()]
    print(f"{label:18}", " | ".join(cells))
