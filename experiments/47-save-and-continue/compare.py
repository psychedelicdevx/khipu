import os, statistics, subprocess, sys, tempfile, time

plain, tried = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
pairs = int(sys.argv[3])


def run(binary, program, keep):
    with tempfile.TemporaryDirectory() as folder:
        extra = ["--keep", os.path.join(folder, "state")] if keep else []
        began = time.time()
        child = subprocess.Popen([binary, *extra, *program.split()], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                                 env={**os.environ, "KHIPU_KEEP_REPORT": "1"})
        saves, last, gap = [], began, 0
        for line in child.stderr:
            if line.startswith("kept "):
                now = time.time()
                gap, last = max(gap, now - last), now
                saves.append([float(part) for part in line.split()[1:]])
            else:
                print("SAID", line, end="")
        out = child.stdout.read()
        child.wait()
        took = time.time() - began
        return took, out, saves, max(gap, time.time() - last)


for program in sys.argv[4:]:
    times, outs = {False: [], True: []}, set()
    stops, wholes, gaps = [], [], []
    for _ in range(pairs or 1):
        for keep in (False, True) if pairs else (True,):
            took, out, saves, gap = run(tried if keep else plain, program, keep)
            times[keep].append(took)
            outs.add(out)
            if keep:
                stops += [s[0] for s in saves]
                wholes += [s[1] for s in saves]
                gaps.append(gap)
    middle = {keep: statistics.median(values or [0]) for keep, values in times.items()}
    show = lambda values: f"{statistics.median(values):.2f} ({min(values):.2f}-{max(values):.2f})"
    print(program, "plain", show(times[False] or [0]), "kept", show(times[True]), f"ratio {middle[True] / (middle[False] or 1):.3f}",
          "same" if len(outs) == 1 else "DIFFERENT", f"longest gap {max(gaps):.1f} s", "saves", len(stops),
          "stop ms", show(stops or [0]), "whole ms", show(wholes or [0]), flush=True)
