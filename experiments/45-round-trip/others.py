"""usage: others.py <khipu before> <khipu after> [rounds]: every contract in the repository, tried by both, or timed"""
import re
import resource
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

from pairs import HERE, HELD_OUT, KNOWN, Pair

ROOT = HERE.parent.parent
programs = {"src/prelude.kp": (ROOT / "src/prelude.kp").read_text() + "\n"}
for path in sorted(ROOT.glob("examples/**/*.kp")) + sorted(ROOT.glob("experiments/**/*.kp")):
    if path.parent.name != "pairs":
        programs[str(path.relative_to(ROOT))] = path.read_text()
for path in sorted(p for folder in ("book", "reference", "docs") for p in (ROOT / folder).rglob("*.md")):
    for i, block in enumerate(re.findall(r"```js\n(.*?)```", path.read_text(), re.S)):
        programs[f"{path.relative_to(ROOT)}, program {i + 1}"] = block
programs = {k: v for k, v in programs.items() if re.search(r"^\s+(requires|ensures) ", v, re.M)}
programs |= {f"the pair {name}": Pair(name).program("ensures+changed", False) for name in KNOWN + HELD_OUT}
khipus = [Path(name).resolve() for name in sys.argv[1:3]]


def run(khipu, text, folder):
    file = Path(folder, "main.kp")
    file.write_text(text)
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    out = subprocess.run([khipu, "test", str(file)], capture_output=True, text=True, timeout=120, cwd=folder).stdout
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    lines = [line for line in out.split("\n") if line.startswith("  ")]
    return lines, after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime


with tempfile.TemporaryDirectory() as folder:
    if len(sys.argv) > 3:
        spent = {}
        for _ in range(int(sys.argv[3])):
            for name, text in programs.items():
                for khipu in khipus:
                    spent.setdefault((name, khipu), []).append(run(khipu, text, folder)[1])
        medians = {key: statistics.median(times) for key, times in spent.items()}
        for label, wanted in (("all", ""), ("without the slow functions", "45-round-trip/slow")):
            totals = [sum(t for (name, k), t in medians.items() if k == khipu and (not wanted or wanted not in name))
                      for khipu in khipus]
            print(f"{label}: {totals[0]:.2f} s before, {totals[1]:.2f} s after, {totals[1] / totals[0]:.2f} times")
    else:
        same = 0
        for name, text in programs.items():
            said = [[re.sub(r"\d+ random calls?", "random calls", line).split("(")[0] for line in run(khipu, text, folder)[0]]
                    for khipu in khipus]
            if said[0] == said[1]:
                same += 1
            else:
                print(name, *(f"{a}  ->  {b.strip()}" for a, b in zip(*said) if a != b), sep="\n    ")
        print(f"{same} of {len(programs)} programs give the same answers")
