"""count.py native|bytecode <binary> <binary> [program ...]

Instructions and cycles of one run of each program with each binary, from /usr/bin/time -l."""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

from measure import environment, programs

mode, *binaries = sys.argv[1:4]
with tempfile.TemporaryDirectory() as folder:
    known = programs(mode, Path(folder))
    for name in sys.argv[4:] or known:
        counts = []
        for binary in binaries:
            command = ["/usr/bin/time", "-l", binary, *known[name]]
            done = subprocess.run(command, capture_output=True, text=True, env=environment(mode))
            counts.append(
                [
                    int(re.search(rf"(\d+)\s+{what}", done.stderr)[1])
                    for what in ("instructions retired", "cycles elapsed")
                ]
            )
        (a, b), (c, d) = counts
        print(f"{name:20} {a / 1e6:9.1f} {c / 1e6:9.1f} {a / c:5.2f} | {b / 1e6:9.1f} {d / 1e6:9.1f} {b / d:5.2f}")
