"""measure.py <runs> <old khipu> <new khipu> [name...]

Run from the root of the repository. The programs of ceiling.py as they are, each in turn with the old build, a copy
of the old build and the new one. A ratio says how many times faster than the old build. The last two are nearly all
compiling: loops that call small functions and end soon after they became native code, and functions that never run."""

import shutil
import statistics
import sys
import tempfile
from pathlib import Path

from ceiling import programs, timed


def compiling():
    small = "".join(f"fn small{at}(a: number, b: number) -> number {{\n    return a * {at} + b\n}}\n" for at in range(4))
    loop = "let sum{0} = 0\nfor i in range(1500) {{\n    sum{0} = small3(small0(i, {0}), small1(sum{0}, small2(i, 2))) % 1009\n}}\n"
    yield "native code", small + "".join(loop.format(at) for at in range(100)) + "print(sum99)\n"
    never = "fn never{0}(a: number) -> number {{\n    let b = small0(a, small1(a, {0}))\n    if b > {0} {{\n        return small2(b, a)\n    }}\n    return small3(a, b)\n}}\n"
    yield "bytecode", small + "".join(never.format(at) for at in range(10000)) + "print(1)\n"


def main():
    runs, old, new, folder = int(sys.argv[1]), sys.argv[2], sys.argv[3], Path(tempfile.mkdtemp())
    again = str(folder / "khipu")
    shutil.copy(old, again)
    builds, ratios = [old, again, new], []
    for name, original in [*(one[:2] for one in programs()), *compiling()]:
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
        if name in ("calls", "closures", "inventory", "tree", "words", "handler"):
            ratios.append(middle[0] / middle[2])
        cells = [f"{at:.1f} ({min(row):.1f} to {max(row):.1f}) {middle[0] / at:.2f}" for at, row in zip(middle, rows)]
        print(f"{name:16}", " | ".join(cells), "" if len(answers) == 1 else "DIFFERENT ANSWERS", flush=True)
    if not sys.argv[4:]:
        print(f"median of the six {statistics.median(ratios):.2f}")


main()
