"""compare.py <old khipu> <new khipu> <first seed> <count> runs generated programs with both and compares output, errors and status."""

import os
import re
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

from generate import Maker

old, new = (os.path.abspath(path) for path in sys.argv[1:3])
first, count = int(sys.argv[3]), int(sys.argv[4])


def run(khipu, folder):
    try:
        done = subprocess.run([khipu, "main.kp"], cwd=folder, capture_output=True, timeout=30)
        return done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired:
        return "timeout", b"", b""


def one(seed):
    with tempfile.TemporaryDirectory() as folder:
        with open(os.path.join(folder, "main.kp"), "w") as file:
            file.write(Maker(seed).program())
        a, b = run(old, folder), run(new, folder)
    message = a[2].decode().split("\n")[0]
    kind = re.sub(r"'[^']*'|\d+", "_", message) if a[0] else "ran to the end"
    return seed, a == b, kind, a[0], len(a[1].splitlines())


kinds, different, lines = Counter(), [], 0
with ThreadPoolExecutor(4) as pool:
    for seed, same, kind, status, printed in pool.map(one, range(first, first + count)):
        kinds[kind if status != "timeout" else "timeout"] += 1
        lines += printed
        if not same:
            different.append(seed)
print(f"{count} programs, {lines} lines printed, {len(different)} different {different[:20]}")
for kind, times in kinds.most_common(int(sys.argv[5]) if len(sys.argv) > 5 else 25):
    print(f"{times:6} {kind[:110]}")
