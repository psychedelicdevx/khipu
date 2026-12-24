"""measure.py <runs> <old khipu> <new khipu> [name...]

Run from the root of the repository. The programs of ceiling.py as they are, each in turn with the old build, a copy
of the old build and the new one. A ratio says how many times faster than the old build."""

import shutil
import statistics
import sys
import tempfile
from pathlib import Path

from ceiling import programs, timed


def main():
    runs, old, new, folder = int(sys.argv[1]), sys.argv[2], sys.argv[3], Path(tempfile.mkdtemp())
    again = str(folder / "khipu")
    shutil.copy(old, again)
    builds, ratios = [old, again, new], []
    for name, original, _ in programs():
        if sys.argv[4:] and name not in sys.argv[4:]:
            continue
        path = folder / "program.kp"
        path.write_text(original)
        rows, answers = [[], [], []], set()
        for turn in range(runs + 1):
            for at in range(3):
                way = (at + turn) % 3
                took, out = timed(builds[way], path)
                answers.add(out)
                if turn:
                    rows[way].append(took)
        middle = [statistics.median(row) for row in rows]
        if "suite" not in name:
            ratios.append(middle[0] / middle[2])
        cells = [f"{at:.1f} ({min(row):.1f} to {max(row):.1f}) {middle[0] / at:.2f}" for at, row in zip(middle, rows)]
        print(f"{name:16}", " | ".join(cells), "" if len(answers) == 1 else "DIFFERENT ANSWERS", flush=True)
    print(f"median of the six {statistics.median(ratios):.2f}")


main()
