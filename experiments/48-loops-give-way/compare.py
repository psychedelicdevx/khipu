"""Runs generated programs on several builds and compares what they print.

    compare.py folder first last khipu khipu... [--replay khipu]

The first build says what is right. With --replay every program is also
recorded on that build and replayed, and the two runs must print the same.

An error names the variables of its function, and those made inside a loop only
if the loop was on the bytecode when it failed, so those are left out.
"""

import argparse
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def run(*command):
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=120)
        return done.returncode, done.stdout, re.sub(r", (i\d+|near|word) = [^,\n]*", "", done.stderr)
    except subprocess.TimeoutExpired:
        return "hangs", "", ""


def check(seed):
    program = str(folder / f"{seed}.kp")
    right = run(options.builds[0], program)
    wrong = [build for build in options.builds[1:] if run(build, program) != right]
    if options.replay:
        with tempfile.TemporaryDirectory() as place:
            tape = os.path.join(place, "tape")
            recorded = run(options.replay, "--record", tape, program)
            replayed = run(options.replay, "replay", tape)
            if recorded[:2] != right[:2]:
                wrong.append("recorded")
            if replayed[:2] != recorded[:2]:
                wrong.append("replayed")
    return seed, right[0], wrong


parser = argparse.ArgumentParser()
parser.add_argument("folder", type=Path)
parser.add_argument("first", type=int)
parser.add_argument("last", type=int)
parser.add_argument("builds", nargs="+")
parser.add_argument("--replay")
options = parser.parse_args()
folder = options.folder
failed = bad = 0
with ThreadPoolExecutor(3) as pool:
    for seed, code, wrong in pool.map(check, range(options.first, options.last)):
        failed += code != 0
        if wrong:
            bad += 1
            print(seed, code, *wrong, flush=True)
print(f"{options.last - options.first} programs, {failed} end with an error, {bad} differ")
sys.exit(bad > 0)
