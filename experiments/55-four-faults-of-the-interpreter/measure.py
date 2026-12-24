"""measure.py programs|suite <runs> <old khipu> <new khipu> [name...]

Run from the root of the repository. Each program runs in turn with the old build, a copy of the old build and the
new one. A ratio says how many times faster than the old build, the first of them how much the machine alone gives."""

import json
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).parent
EIGHT = {name: HERE.parent / folder / f"{name}.kp" for folder, names in {
    "43-builtins-read-in-place": ["page", "slugs", "table"],
    "28-eight-byte-values": ["words", "json", "inventory", "tree"],
    HERE.name: ["handler"],
}.items() for name in names}


def suite(folder):
    programs = {}
    for one in json.loads(Path("benchmarks/suite.json").read_text())["benchmarks"]:
        text = Path("benchmarks", one["path"] + ".kp").read_text()
        if one["sustained"]:
            text = re.sub(r"^(let N = )\d+", rf"\g<1>{one['sustained']}", text, count=1, flags=re.M)
        programs[one["name"]] = folder / f"{one['name']}.kp"
        programs[one["name"]].write_text(text)
    return programs


def timed(build, program):
    start = time.perf_counter()
    out = subprocess.run([build, program], stdout=subprocess.PIPE, check=True).stdout
    return (time.perf_counter() - start) * 1000, out


def main():
    which, runs, old, new = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
    folder = Path(tempfile.mkdtemp())
    again = str(folder / "khipu")
    shutil.copy(old, again)
    builds = [old, again, new]
    programs = suite(folder) if which == "suite" else EIGHT
    ratios = []
    for name in sys.argv[5:] or programs:
        rows, answers = [[], [], []], set()
        for turn in range(runs + 1):
            for at in range(3):
                way = (at + turn) % 3
                took, out = timed(builds[way], programs[name])
                answers.add(out)
                if turn:
                    rows[way].append(took)
        middle = [statistics.median(row) for row in rows]
        ratios.append([middle[0] / value for value in middle])
        cells = [f"{at:.1f} ({min(row):.1f} to {max(row):.1f}) {ratio:.2f}" for at, row, ratio in zip(middle, rows, ratios[-1])]
        print(f"{name:14}", " | ".join(cells), "" if len(answers) == 1 else "DIFFERENT ANSWERS", flush=True)
    print("median        ", " | ".join(f"{statistics.median(side):.2f}" for side in zip(*ratios)))


main()
