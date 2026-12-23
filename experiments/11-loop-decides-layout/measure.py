import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
KHIPU = HERE.parent.parent / "target" / "release" / "khipu"


def once(command):
    began = time.perf_counter()
    output = subprocess.run(command, capture_output=True, text=True, check=True).stdout
    return (time.perf_counter() - began) * 1000, output


runs = int(sys.argv[1])
programs = [spec.split(":") for spec in sys.argv[2:]]
commands = [[KHIPU, HERE / f"{name}.kp", *args.split(",")] for name, args in programs]
times = [[] for _ in commands]
outputs = [set() for _ in commands]
for command in commands:
    once(command)
for _ in range(runs):
    for at, command in enumerate(commands):
        took, output = once(command)
        times[at].append(took)
        outputs[at].add(output.strip())
for (name, args), took, output in zip(programs, times, outputs):
    took.sort()
    print(f"{name:22} {args:28} {took[len(took) // 2]:9.2f} ms  {took[0]:.2f}-{took[-1]:.2f}  {' '.join(output)}")
