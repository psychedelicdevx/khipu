"""appends.py <runs> <old khipu> <new khipu> [line...] times a text that grows by several parts a turn, for 160,000 and 320,000 turns."""

import statistics
import subprocess
import sys
import tempfile
import time

PROGRAM = """fn same(x: any) -> any {
    return x
}
fn build(n: number) -> number {
    let out: any = ""
    let a: any = "ab"
    let b: any = ","
    for i in range(n) {
        LINE
    }
    return out.len()
}
print(build(TURNS))
"""
LINES = ["out = out + a + b", 'out = out + a + ","', 'out = out + "<li>" + same(a) + "</li>"']

runs, builds = int(sys.argv[1]), sys.argv[2:4]
LINES = [LINES[int(at)] for at in sys.argv[4:]] or LINES
for line in LINES:
    for turns in (160_000, 320_000):
        took, answers = [[], []], set()
        with tempfile.NamedTemporaryFile("w", suffix=".kp") as file:
            file.write(PROGRAM.replace("LINE", line).replace("TURNS", str(turns)))
            file.flush()
            for turn in range(runs):
                for at in (0, 1) if turn % 2 else (1, 0):
                    start = time.perf_counter()
                    answers.add(subprocess.run([builds[at], file.name], capture_output=True, check=True).stdout)
                    took[at].append((time.perf_counter() - start) * 1000)
        cells = [f"{statistics.median(row):.0f} ({min(row):.0f} to {max(row):.0f})" for row in took]
        print(f"{line:42} {turns:7}", " | ".join(cells), "" if len(answers) == 1 else "DIFFERENT ANSWERS", flush=True)
