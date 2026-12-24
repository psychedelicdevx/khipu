import os, statistics, subprocess, sys, time
binaries = [os.path.abspath(p) for p in sys.argv[1:3]]
programs = sorted(os.path.join(d, f) for d, _, fs in os.walk(os.path.abspath(sys.argv[3])) for f in fs if f.endswith(".kp") and "http" not in d and "results" not in d)
part, parts, limit = int(sys.argv[4]), int(sys.argv[5]), time.time() + float(sys.argv[6])
programs = programs[part::parts]
times = {p: ([], []) for p in programs}
while time.time() < limit:
    for p in programs:
        for which in (0, 1):
            began = time.perf_counter()
            subprocess.run([binaries[which], p], capture_output=True, timeout=60, cwd=os.path.dirname(p), check=True)
            times[p][which].append(time.perf_counter() - began)
        if time.time() > limit:
            break
for p in programs:
    a, b = times[p]
    b = b or [0]
    print(f"{os.path.basename(p):28} n={len(b)} base {statistics.median(a)*1e3:8.1f} ({min(a)*1e3:.1f}-{max(a)*1e3:.1f}) new {statistics.median(b)*1e3:8.1f} ({min(b)*1e3:.1f}-{max(b)*1e3:.1f}) median {statistics.median(b)/statistics.median(a):.3f} best {min(b)/min(a):.3f}")
