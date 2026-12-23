"""Medians of what the builds with timing.patch print, in microseconds.

python3 inside.py <before> <after> start <program.kp>...
python3 inside.py <before> <after> tasks <program.kp>...
"""
import os
import re
import statistics
import subprocess
import sys

builds, what, programs = sys.argv[1:3], sys.argv[3], sys.argv[4:]
RUNS = 31
found = {}
for run in range(-2, RUNS):
    for program in programs:
        for build in builds:
            env = dict(os.environ, KHIPU_STOP="1") if what == "start" else os.environ
            text = subprocess.run([build, program], capture_output=True, text=True, env=env, timeout=20).stdout
            seen = {}
            for worker, turn, took in re.findall(r"^(?:(\S+) (\d+) )?(\d+)$", text, re.M):
                kind = f"task {turn}" if turn else "start"
                seen.setdefault(kind, []).append(int(took) / 1000)
            for kind, times in seen.items():
                if run >= 0:
                    found.setdefault((program, kind, build), []).append(statistics.median(times))
for (program, kind, build), times in sorted(found.items()):
    print(f"{statistics.median(times):8.0f} us  ({min(times):.0f} to {max(times):.0f})  {len(times)} runs  {kind}  {os.path.basename(build)}  {program}")
