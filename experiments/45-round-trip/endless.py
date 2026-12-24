"""usage: endless.py <khipu>: the 13 faults that make a loop without an end"""
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from pairs import Pair, faults

STRICT = ("hex", "cookies", "headers")
ENDLESS = [("json", 84, "true"), ("json", 87, "+"), ("base64", 58, "at = at + 4"), ("hex", 29, "at = at + 2"),
           ("query", 47, "at = at + 3"), ("query", 50, "at = at + 1"), ("password", 22, "at = at + 3"),
           ("library_base64", 20, "+"), ("library_base64", 20, "at = at + 3"), ("library_base64", 28, "size = size - 1"),
           ("library_query", 66, "+"), ("library_query", 66, "at = at + 1"), ("library_query", 72, "at = at + 3")]
found = 0
with tempfile.TemporaryDirectory() as folder:
    for name, line, old in ENDLESS:
        pair = Pair(name)
        [text] = [f[3] for f in faults(pair.source) if f[0] == line and f[1].strip() == old]
        file = Path(folder, "main.kp")
        file.write_text(pair.program("ensures+changed", name in STRICT, text=text))
        start = time.perf_counter()
        done = subprocess.run([sys.argv[1], "test", str(file)], capture_output=True, text=True)
        took = time.perf_counter() - start
        found += done.returncode == 1
        said = [l.strip() for l in (done.stdout + done.stderr).split("\n") if l.startswith(("  ✗", "  -", "error"))]
        print(f"{name}.kp:{line} without or with another '{old}': exit {done.returncode}, {took:.2f} s", *said, sep="\n    ")
print(f"{found} of {len(ENDLESS)} reported")
