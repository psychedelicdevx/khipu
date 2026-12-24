"""compare.py <old khipu> <new khipu> <first seed> <count> [programs|edges|tapes]

Runs generated programs with both builds and compares output, errors with their notes and lines, and the status. With
tapes, what one build recorded is replayed by the other."""

import collections
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

from edges import Edges
from generate import Maker

old, new = (os.path.abspath(path) for path in sys.argv[1:3])
first, count = int(sys.argv[3]), int(sys.argv[4])
way = sys.argv[5] if len(sys.argv) > 5 else "programs"


def run(folder, *command):
    try:
        done = subprocess.run(command, cwd=folder, capture_output=True, timeout=60)
        return done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired:
        return "timeout", b"", b""


def one(seed):
    with tempfile.TemporaryDirectory() as folder:
        with open(os.path.join(folder, "main.kp"), "w") as file:
            file.write((Edges if way == "edges" else Maker)(seed).program())
        if way == "tapes":
            answers = [run(folder, old, "--record", "old.tape", "main.kp"), run(folder, new, "--record", "new.tape", "main.kp"),
                       run(folder, new, "replay", "old.tape"), run(folder, old, "replay", "new.tape")]
            shown = [(status, out, re.sub(rb"(?m)^khipu: .*\n", b"", err)) for status, out, err in answers]
            return seed, all(answer == shown[0] for answer in shown), shown[0]
        words = ["test", "main.kp"] if way == "edges" else ["main.kp"]
        a, b = run(folder, old, *words), run(folder, new, *words)
        return seed, a == b, a


kinds, different, lines = collections.Counter(), [], 0
with ThreadPoolExecutor(3) as pool:
    for seed, same, (status, out, err) in pool.map(one, range(first, first + count)):
        text = (out + err).decode()
        kinds.update(re.sub(r"'[^']*'|[\d.]+", "_", line) for line in re.findall(r"(?m)^error.*", text))
        kinds["timeout" if status == "timeout" else "ran to the end"] += status in (0, "timeout")
        lines += text.count("\n")
        if not same:
            different.append(seed)
print(f"{way}: {count} from {first}, {lines} lines, {len(kinds)} kinds of ending, {len(different)} different {different[:20]}")
for kind, times in kinds.most_common(int(os.environ.get("TOP", "8"))):
    print(f"{times:7} {kind[:110]}")
