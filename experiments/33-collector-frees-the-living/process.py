import json, os, re, statistics, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
BINARY, OUT = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
counted = json.load(open(os.path.join(OUT, "programs.json")))
names = ["empty", "sieve", "lists", "matrix", "struct_list", "derived", "readings", "orders"]
times = {name: [] for name in names}
sizes = {name: [] for name in names}
for _ in range(9):
    for name in names:
        own = os.path.join(HERE, name + ".kp")
        path = own if os.path.exists(own) else os.path.join(OUT, name + ".kp")
        env = {**os.environ, "READINGS": os.path.join(OUT, "readings.csv"), "TRACE_BYTECODE": "1"}
        env.pop("TRACE", None)
        began = time.perf_counter()
        done = subprocess.run(["/usr/bin/time", "-l", BINARY, path], env=env, capture_output=True, text=True, check=True)
        times[name].append((time.perf_counter() - began) * 1000)
        sizes[name].append(int(re.search(r"(\d+)  peak memory footprint", done.stderr).group(1)) / 1024)
start = statistics.median(times["empty"])
print(f"{'':12} {'ms, median (range)':>26} {'process KB':>11} {'values KB':>10} {'again ms':>9} {'one maker ms':>13}")
for name in names:
    row = counted[name]
    middle = statistics.median(times[name])
    last = row["depth"]["all"]
    whole = max(row["total"], 1) / max(row["end"], 1) * (middle - start)
    again, makers = whole * last["work"] / max(row["total"], 1), max(last["makers"], 1)
    print(f"{name:12} {middle:8.1f} ({min(times[name]):.1f}–{max(times[name]):.1f})".ljust(39)
          + f" {statistics.median(sizes[name]):11.0f} {row['peak'] / 1024:10.0f} {again:9.2f} {again / makers:13.4f}")
