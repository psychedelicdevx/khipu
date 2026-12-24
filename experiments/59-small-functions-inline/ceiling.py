"""ceiling.py <runs> <khipu that accepts names with #> [name...]

Run from the root of the repository. Each program runs in turn as it is, as it is once more, and with its small
functions put inline by hand. A ratio says how many times faster than the first."""

import re
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).parent
EIGHT = HERE.parent / "28-eight-byte-values"


def turns(path, count):
    return re.sub(r"^(let N = )\d+", rf"\g<1>{count}", path.read_text(), count=1, flags=re.M)


def tree(*levels):
    return subprocess.run([sys.executable, HERE / "tree.py", *levels], stdout=subprocess.PIPE, text=True, check=True).stdout


def programs():
    for name, count in ("calls", 3000000), ("closures", 5000000):
        original = Path("benchmarks/functions", f"{name}.kp")
        for size, label in (10 * count, name), (count, f"{name}, suite"):
            yield label, turns(original, size), {"inline": turns(HERE / f"{name}.kp", size)}
    yield "inventory", (EIGHT / "inventory.kp").read_text(), {"inline": (HERE / "inventory.kp").read_text()}
    yield "tree", (EIGHT / "tree.kp").read_text(), {
        "one level": tree("2"),
        "one level, guard": tree("2", "guard"),
        "two levels": tree("3"),
        "two levels, guard": tree("3", "guard"),
        "guard alone": tree("1", "guard"),
    }
    yield "words", (EIGHT / "words.kp").read_text(), {"inline": (HERE / "words.kp").read_text()}
    handler = HERE.parent / "55-four-faults-of-the-interpreter/handler.kp"
    yield "handler", handler.read_text(), {"inline": (HERE / "handler.kp").read_text()}


def timed(khipu, program):
    start = time.perf_counter()
    out = subprocess.run([khipu, program], stdout=subprocess.PIPE, check=True).stdout
    return (time.perf_counter() - start) * 1000, out


def main():
    runs, khipu, folder = int(sys.argv[1]), sys.argv[2], Path(tempfile.mkdtemp())
    for name, original, inlined in programs():
        if sys.argv[3:] and name not in sys.argv[3:]:
            continue
        texts = {"as it is": original, "once more": original, **inlined}
        files = []
        for at, text in enumerate(texts.values()):
            files.append(folder / f"{at}.kp")
            files[-1].write_text(text)
        rows, answers = [[] for _ in files], set()
        for turn in range(runs + 1):
            for step in range(len(files)):
                way = (step + turn) % len(files)
                took, out = timed(khipu, files[way])
                answers.add(out)
                if turn:
                    rows[way].append(took)
        first = statistics.median(rows[0])
        print(name, "" if len(answers) == 1 else "DIFFERENT ANSWERS")
        for label, row in zip(texts, rows):
            middle = statistics.median(row)
            print(f"  {label:18} {middle:7.1f} ({min(row):.1f} to {max(row):.1f}) {first / middle:.2f}", flush=True)


if __name__ == "__main__":
    main()
