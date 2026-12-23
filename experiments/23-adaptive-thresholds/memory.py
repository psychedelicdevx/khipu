import os
import re
import subprocess
from pathlib import Path

HERE = Path(__file__).parent
KHIPU = HERE.parent.parent / "target" / "release" / "khipu"
VALUES = [32_768, 131_072, 524_288, 2_097_152]
NAMES = ["keep", "drop", "cycles", "worker-cycles"]


def peak(name, value):
    done = subprocess.run(["/usr/bin/time", "-l", KHIPU, HERE / f"{name}.kp"], env={**os.environ, "GC": str(value)}, capture_output=True, text=True, check=True)
    return int(re.search(r"(\d+)\s+maximum resident", done.stderr).group(1)) / 1e6


print("| peak memory, MB | " + " | ".join(f"{value:,}" for value in VALUES) + " |\n|---" * 1 + "|---" * len(VALUES) + "|")
for name in NAMES:
    print(f"| {name} | " + " | ".join(f"{sorted(peak(name, value) for _ in range(3))[1]:.0f}" for value in VALUES) + " |")
