"""compiling.py <runs> <old khipu> <new khipu> times a program of 36,000 lines that only defines functions, with a copy of the old build."""

import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ONE = """fn look{0}(rows: list<list>, thing: record, word: string, at: number) -> any {{
    let found: any = none
    for row in rows {{
        if row[0] == word && row[1] != none {{
            found = row[at]
        }}
        if row[1] == thing.count {{
            found = thing.name + word
        }}
    }}
    if thing.name != word || thing.count < 1 {{
        thing.count = thing.count - 1
        found = same(thing.name) == word
    }}
    if found == none {{
        return word
    }}
    return found
}}
"""
folder = Path(tempfile.mkdtemp())
program = folder / "main.kp"
program.write_text("fn same(x: any) -> any { return x }\n" + "".join(ONE.format(at) for at in range(2000)) + "print(1)\n")
shutil.copy(sys.argv[2], folder / "khipu")
builds = [sys.argv[2], str(folder / "khipu"), sys.argv[3]]
rows = [[], [], []]
for turn in range(int(sys.argv[1]) + 1):
    for at in range(3):
        way = (turn + at) % 3
        start = time.perf_counter()
        subprocess.run([builds[way], program], check=True, stdout=subprocess.DEVNULL)
        if turn:
            rows[way].append((time.perf_counter() - start) * 1000)
print(" | ".join(f"{statistics.median(row):.1f} ({min(row):.1f} to {max(row):.1f}) {statistics.median(row) / statistics.median(rows[0]):.3f}" for row in rows))
