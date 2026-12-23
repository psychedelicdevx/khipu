"""measure.py <runs> native|bytecode <binary,binary,...> [program ...]

Runs from the root of the repository. The first binary is what the others are compared
with, and `bytecode` sets NO_NATIVE, which only the throwaway builds understand. All
binaries take turns, each round starting with another one, after one round that is not
counted. A program is a name from the lists below, or all of them if none is given."""

import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

LOOPS = {
    "dot": 400_000,
    "scale_add": 400_000,
    "largest": 400_000,
    "smooth": 400_000,
    "scale_add_while": 400_000,
    "columns": 100_000,
    "rows": 100_000,
}
MIXED = ["mixed_list", "inventory", "tree", "accounts", "expressions", "pipeline", "words", "json"]


def programs(mode, folder):
    found = {}
    for entry in json.loads(Path("benchmarks/suite.json").read_text())["benchmarks"]:
        source = Path("benchmarks", entry["path"] + ".kp").read_text()
        if entry["sustained"]:
            source = re.sub(r"^let N = \d+", f"let N = {entry['sustained']}", source, flags=re.M)
        path = folder / f"{entry['name']}.kp"
        path.write_text(source)
        found[entry["name"]] = [str(path)]
    for name, rounds in LOOPS.items():
        rounds = rounds if mode == "native" else rounds // 100
        found[name] = [f"experiments/22-bounds-once/{name}.kp", str(rounds), "2000"]
    for name in MIXED:
        found[name] = [f"experiments/28-eight-byte-values/{name}.kp"]
    for path in sorted(Path(__file__).parent.glob("*.kp")):
        found[path.stem] = [str(path)]
    return found


def environment(mode):
    return dict(os.environ, NO_NATIVE="1") if mode == "bytecode" else dict(os.environ)


def once(command, env):
    start = time.perf_counter()
    done = subprocess.run(command, capture_output=True, text=True, env=env)
    if done.returncode:
        sys.exit(f"{command}: {done.stdout}{done.stderr}")
    return (time.perf_counter() - start) * 1000, done.stdout


def main():
    runs, mode, binaries = int(sys.argv[1]), sys.argv[2], sys.argv[3].split(",")
    env = environment(mode)
    with tempfile.TemporaryDirectory() as folder:
        known = programs(mode, Path(folder))
        names = sys.argv[4:] or list(known)
        empty = None
        for name in ["empty"] + [name for name in names if name != "empty"]:
            took = {binary: [] for binary in binaries}
            outputs = set()
            for turn in range(runs + 1):
                at = turn % len(binaries)
                for binary in binaries[at:] + binaries[:at]:
                    elapsed, output = once([binary, *known[name]], env)
                    outputs.add(output)
                    if turn:
                        took[binary].append(elapsed)
            middle = [statistics.median(took[binary]) for binary in binaries]
            empty = empty or middle
            cells = [
                f"{median:.2f} ({min(took[binary]):.1f}-{max(took[binary]):.1f})"
                for median, binary in zip(middle, binaries)
            ]
            whole = " ".join(f"{middle[0] / one:.2f}" for one in middle[1:])
            less = [one - start for one, start in zip(middle, empty)]
            inner = " ".join(f"{less[0] / one:.2f}" for one in less[1:]) if name != "empty" else ""
            same = "" if len(outputs) == 1 else "  OUTPUTS DIFFER"
            print(f"{name:16} {' '.join(cells)} | {whole} | {inner}{same}", flush=True)


if __name__ == "__main__":
    main()
