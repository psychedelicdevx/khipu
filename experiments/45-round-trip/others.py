"""usage: others.py <khipu before> <khipu after>: every contract in the repository, tried by both"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from pairs import HERE

ROOT = HERE.parent.parent
programs = {}
for path in sorted(ROOT.glob("examples/**/*.kp")) + sorted(ROOT.glob("experiments/**/*.kp")):
    if HERE not in path.parents:
        programs[str(path.relative_to(ROOT))] = path.read_text()
for path in sorted(p for folder in ("book", "reference", "docs") for p in (ROOT / folder).rglob("*.md")):
    for i, block in enumerate(re.findall(r"```js\n(.*?)```", path.read_text(), re.S)):
        programs[f"{path.relative_to(ROOT)}, program {i + 1}"] = block
programs = {k: v for k, v in programs.items() if re.search(r"^\s+(requires|ensures) ", v, re.M)}
same = tried = 0
with tempfile.TemporaryDirectory() as folder:
    for name, text in programs.items():
        file = Path(folder, "main.kp")
        file.write_text(text)
        said = []
        for khipu in map(Path.resolve, map(Path, sys.argv[1:3])):
            done = subprocess.run([khipu, "test", str(file)], capture_output=True, text=True, timeout=120, cwd=folder)
            said.append([re.sub(r"\d+ random calls?", "random calls", line).split("(")[0]
                         for line in done.stdout.split("\n") if line.startswith("  ")])
        tried += 1
        if said[0] == said[1]:
            same += 1
        else:
            print(name, *said, sep="\n    ")
print(f"{same} of {tried} programs give the same answers")
