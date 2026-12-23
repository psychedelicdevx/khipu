import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent


def once(command):
    began = time.perf_counter()
    output = subprocess.run(command, capture_output=True, text=True, check=True).stdout
    return (time.perf_counter() - began) * 1000, output


runs = int(sys.argv[1])
binaries = sys.argv[2].split(",")
for spec in sys.argv[3:]:
    name, args = spec.split(":")
    path = Path(name) if name.endswith(".kp") else HERE / f"{name}.kp"
    commands = [[binary, path, *filter(None, args.split(","))] for binary in binaries]
    times = [[] for _ in commands]
    outputs = {once(command)[1] for command in commands}
    for _ in range(runs):
        for took, command in zip(times, commands):
            elapsed, output = once(command)
            took.append(elapsed)
            outputs.add(output)
    cells = []
    for took in times:
        took.sort()
        cells.append(f"{took[len(took) // 2]:9.2f} ({took[0]:.2f}-{took[-1]:.2f})")
    first = times[0][len(times[0]) // 2]
    ratios = " ".join(f"{first / took[len(took) // 2]:.2f}x" for took in times[1:])
    same = "same output" if len(outputs) == 1 else "OUTPUTS DIFFER"
    print(f"{path.stem:16} {args:14} {' '.join(cells)}  {ratios}  {same}", flush=True)
