import json, os, random, re, statistics, subprocess, sys, tempfile, time

FOLDER, ROUNDS, BINARIES = sys.argv[1], int(sys.argv[2]), [os.path.abspath(binary) for binary in sys.argv[3].split(",")]
ONLY = sys.argv[4].split(",") if len(sys.argv) > 4 else None
if os.path.isfile(FOLDER):
    root, sized = os.path.dirname(FOLDER), tempfile.mkdtemp()
    PROGRAMS = {}
    for entry in json.load(open(FOLDER))["benchmarks"]:
        text = open(os.path.join(root, entry["path"] + ".kp")).read()
        if entry["sustained"]:
            text = re.sub(r"(?m)^let N = .*$", f"let N = {entry['sustained']}", text)
        PROGRAMS[entry["name"]] = os.path.join(sized, entry["name"] + ".kp")
        with open(PROGRAMS[entry["name"]], "w") as file:
            file.write(text)
else:
    PROGRAMS = {name[:-3]: os.path.join(FOLDER, name) for name in sorted(os.listdir(FOLDER)) if name.endswith(".kp")}

for name, path in PROGRAMS.items():
    if ONLY and name not in ONLY:
        continue
    times = {binary: [] for binary in BINARIES}
    answers = set()
    for turn in range(ROUNDS + 1):
        for binary in random.sample(BINARIES, len(BINARIES)):
            start = time.perf_counter()
            result = subprocess.run([binary, path], capture_output=True, text=True, timeout=60)
            took = (time.perf_counter() - start) * 1000
            answers.add((result.returncode, result.stdout, result.stderr))
            if turn:
                times[binary].append(took)
    cells = [f"{statistics.median(t):7.1f} ({min(t):.1f}-{max(t):.1f})" for t in times.values()]
    print(f"{name:14}", " ".join(f"{cell:>24}" for cell in cells), "" if len(answers) == 1 else "ANSWERS DIFFER", flush=True)
