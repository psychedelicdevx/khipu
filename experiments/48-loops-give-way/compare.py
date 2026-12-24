"""Runs generated programs on several builds and compares what they print.

    compare.py folder first last khipu khipu... [--replay khipu]

The first build says what is right. With --replay every program is also
recorded on that build and replayed, and the two runs must print the same.

An error names the variables of its function, and those made inside a loop only
if the loop was on the bytecode when it failed, so those are left out.

When several tasks fail, it is chance which of them is the first to print its
error and how many do before the process ends, on the first build too. A build
that prints something else is right if every error it prints is one that the
first build prints in one of 60 runs, with the same output and exit code. The
process may end while an error is being printed, so a beginning of one counts.
"""

import argparse
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


LOOP_ONLY = r", (i\d+|near|word) = (Dot \{[^}\n]*\}|[^,\n]*)"


def errors(ran):
    return ran[:2], set(re.split(r"(?m)^(?=error\[)", ran[2]))


def raced(program, found, right):
    known, (same, wanted) = errors(right), errors(found)
    for _ in range(60):
        if same != known[0] or explained(wanted, known[1]):
            break
        known[1].update(errors(run(options.builds[0], program))[1])
    return same == known[0] and explained(wanted, known[1])


def explained(wanted, known):
    return all(any(error.startswith(part) for error in known) for part in wanted)


def run(*command):
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=120)
        return done.returncode, done.stdout, re.sub(LOOP_ONLY, "", done.stderr)
    except subprocess.TimeoutExpired:
        return "hangs", "", ""


def check(seed):
    program = str(folder / f"{seed}.kp")
    right = run(options.builds[0], program)
    wrong, chance = [], False
    for build in options.builds[1:]:
        found = run(build, program)
        if found != right:
            fine = found[2].count("error[") > 0 and raced(program, found, right)
            chance |= fine
            wrong += [] if fine else [build]
    if options.replay:
        with tempfile.TemporaryDirectory() as place:
            tape = os.path.join(place, "tape")
            recorded = run(options.replay, "--record", tape, program)
            replayed = run(options.replay, "replay", tape)
            if recorded[:2] != right[:2]:
                wrong.append("recorded")
            if replayed[:2] != recorded[:2]:
                wrong.append("replayed")
    return seed, right[0], wrong, chance


parser = argparse.ArgumentParser()
parser.add_argument("folder", type=Path)
parser.add_argument("first", type=int)
parser.add_argument("last", type=int)
parser.add_argument("builds", nargs="+")
parser.add_argument("--replay")
options = parser.parse_args()
folder = options.folder
failed = bad = chances = 0
with ThreadPoolExecutor(3) as pool:
    for seed, code, wrong, chance in pool.map(check, range(options.first, options.last)):
        failed += code != 0
        chances += chance
        if wrong:
            bad += 1
            print(seed, code, *wrong, flush=True)
print(f"{options.last - options.first} programs, {failed} end with an error, {bad} differ, {chances} fail in several tasks and printed another of them first")
sys.exit(bad > 0)
