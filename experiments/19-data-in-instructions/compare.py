import os, re, statistics, subprocess, sys, tempfile, time
from pathlib import Path

if len(sys.argv) < 4:
    sys.exit("usage: compare.py runs label=binary[:probe][@directory],... program.kp[:N] ...")
runs = int(sys.argv[1])
sides = []
for side in sys.argv[2].split(","):
    label, _, command = side.partition("=")
    command, _, instead = command.partition("@")
    binary, _, probe = command.partition(":")
    sides.append((label, instead, os.path.abspath(binary), {**os.environ, "KHIPU_PROBE": probe.replace("+", ",")}))
work = Path(tempfile.mkdtemp())
for argument in sys.argv[3:]:
    path, _, size = argument.partition(":")
    programs = {}
    for label, instead, _, _ in sides:
        text = (Path(instead) / Path(path).name if instead else Path(path)).read_text()
        if size:
            text = re.sub(r"^let N = \d+", f"let N = {size}", text, flags=re.M)
        programs[label] = work / f"{label}-{Path(path).name}"
        programs[label].write_text(text)
    times, outputs = {label: [] for label in programs}, {}
    for turn in range(runs + 1):
        for label, _, binary, env in sides if turn % 2 else sides[::-1]:
            start = time.perf_counter()
            done = subprocess.run([binary, str(programs[label])], capture_output=True, text=True, env=env, timeout=60)
            if turn:
                times[label].append((time.perf_counter() - start) * 1000)
            outputs[label] = done.stdout.strip()[:60] + (done.stderr.strip()[:80] if done.returncode else "")
    first = statistics.median(times[sides[0][0]])
    for label in programs:
        middle = statistics.median(times[label])
        print(f"{Path(path).stem:14} {label:9} {middle:8.1f} ms  {first / middle:5.2f}x  {min(times[label]):.1f} to {max(times[label]):.1f}  -> {outputs[label]}")
