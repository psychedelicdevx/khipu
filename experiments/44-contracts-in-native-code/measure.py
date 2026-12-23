"""measure.py <runs> <binary,binary,...> <program>:<rounds> ...

Runs from the root of the repository. All pairs of a binary and a program given in one call
take turns, each round starting with another one, after one round that is not counted. The
last column has the time of `empty` with the same binary taken off. A program that is not in
this folder is one of the suite, and its size is set to the rounds."""

import re
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).parent


def once(folder, binary, program, rounds):
    path = HERE / f"{program}.kp"
    if not path.exists():
        source = Path("benchmarks", f"{program}.kp").read_text()
        path = Path(folder, program.replace("/", "-") + ".kp")
        path.write_text(re.sub(r"^let N = \d+", f"let N = {rounds}", source, flags=re.M))
    start = time.perf_counter()
    done = subprocess.run([binary, str(path), rounds], capture_output=True, text=True)
    return (time.perf_counter() - start) * 1000, done.stdout + done.stderr


def main():
    runs, binaries = int(sys.argv[1]), sys.argv[2].split(",")
    wanted = [tuple(program.split(":")) for program in ["empty:0", *sys.argv[3:]]]
    pairs = [(binary, *program) for program in wanted for binary in binaries]
    took = {pair: [] for pair in pairs}
    outputs = {}
    with tempfile.TemporaryDirectory() as folder:
        for turn in range(runs + 1):
            at = turn * 5 % len(pairs)
            for pair in pairs[at:] + pairs[:at]:
                elapsed, output = once(folder, *pair)
                outputs.setdefault(pair, set()).add(output)
                if turn:
                    took[pair].append(elapsed)
    middle = {pair: statistics.median(times) for pair, times in took.items()}
    for program in wanted:
        printed = set().union(*(outputs[(binary, *program)] for binary in binaries))
        for binary in binaries:
            pair = (binary, *program)
            inside = middle[pair] - middle[(binary, "empty", "0")]
            spread = f"({min(took[pair]):.1f} to {max(took[pair]):.1f})"
            differ = "" if len(printed) == 1 else "  OUTPUTS DIFFER"
            print(f"{':'.join(program):24} {Path(binary).name:8} {middle[pair]:8.2f} {spread:20} {inside:8.2f}{differ}")


if __name__ == "__main__":
    main()
