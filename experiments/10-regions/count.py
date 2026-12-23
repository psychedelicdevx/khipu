import glob, json, os, re, subprocess, sys, tempfile, time

BINARY = os.path.abspath(sys.argv[1])
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = tempfile.mkdtemp()


def counted(command, bytecode, cwd=ROOT, load=None, extra=None):
    path = os.path.join(OUT, "trace.json")
    if os.path.exists(path):
        os.remove(path)
    env = {**os.environ, "TRACE": path, **(extra or {})}
    if bytecode:
        env["TRACE_BYTECODE"] = "1"
    process = subprocess.Popen(
        [BINARY, *command], cwd=cwd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE
    )
    if load:
        load(process)
    try:
        errors = process.communicate(timeout=120)[1]
    except subprocess.TimeoutExpired:
        process.kill()
        sys.exit(f"{command} did not end")
    if process.returncode not in (0, -15):
        print(command, "exit", process.returncode, errors.decode()[:200], file=sys.stderr)
    return json.load(open(path)) if os.path.exists(path) else None


def total(trace):
    out = dict.fromkeys(
        "made escaped parent later held in_loop outlived left_task swept reused clones drops frees".split(), 0
    )
    out["top"] = 0
    for name, kind in trace["kinds"].items():
        if name != "other":
            for key in ("clones", "drops", "frees"):
                out[key] += kind[key]
        for side in ("function", "top"):
            row = kind[side]
            alive = row["made"] - row["own_frame"] - row["parent_frame"] - row["later"]
            alive_function = alive if side == "function" else 0
            out["made"] += row["made"]
            out["top"] += row["made"] if side == "top" else 0
            out["parent"] += row["parent_frame"]
            out["later"] += row["later"]
            out["held"] += alive
            out["escaped"] += row["parent_frame"] + row["later"] + alive_function
            out["in_loop"] += row["in_loop"]
            out["outlived"] += row["in_loop"] - row["same_turn"]
            out["left_task"] += row["left_task"]
            out["reused"] += row["reused"]
            out["swept"] += row["swept"]
    out["mallocs"] = trace["mallocs"]
    out["homeless"] = trace["homeless"]
    return out


def show(name, row):
    def share(part, whole):
        return f"{100 * part / whole:5.1f}%" if whole else "    -"

    print(
        f"{name:22} {row['made']:>9} {row['top']:>9} {share(row['made'] - row['escaped'], row['made'])}"
        f" {share(row['parent'], row['made'])} {share(row['later'], row['made'])} {row['held']:>8}"
        f" {share(row['in_loop'] - row['outlived'], row['in_loop'])} {row['left_task']:>7} {row['swept']:>7}"
        f" {row['reused']:>8} {row['mallocs']:>9} {row['clones']:>10} {row['drops']:>10} {row['frees']:>9}"
    )


def group(title, runs):
    print(f"\n{title}\n{'':22} {'made':>9} {'at top':>9} {'stayed':>6} {'parent':>6} {'later':>6} {'at end':>8}"
          f" {'turn':>6} {'left':>7} {'swept':>7} {'reused':>8} {'mallocs':>9} {'clones':>10} {'drops':>10} {'frees':>9}")
    pool = {}
    for name, trace in runs:
        if not trace:
            print(f"{name:22} no trace")
            continue
        row = total(trace)
        show(name, row)
        for key, value in row.items():
            pool[key] = pool.get(key, 0) + value
        kinds = {k: v["function"]["made"] + v["top"]["made"] for k, v in trace["kinds"].items()}
        print("  " + ", ".join(f"{k} {n}" for k, n in kinds.items() if n), file=sys.stderr)
    show("pooled", pool)


def sized(bench):
    source = open(os.path.join(ROOT, "benchmarks", bench["path"] + ".kp")).read()
    path = os.path.join(OUT, bench["name"] + ".kp")
    size = bench.get("cold")
    if size is not None:
        source = re.sub(r"^let N = \d+", f"let N = {size}", source, count=1, flags=re.M)
    open(path, "w").write(source)
    return path


def serve(paths):
    def load(process):
        time.sleep(1.5)
        for path in paths:
            subprocess.run(["curl", "-s", "-o", "/dev/null", f"http://127.0.0.1:18410{path}"])
            subprocess.run(["wrk", "-t1", "-c8", "-d1s", f"http://127.0.0.1:18410{path}"], stdout=subprocess.DEVNULL)
        process.terminate()

    return load


what = sys.argv[2] if len(sys.argv) > 2 else "all"
for bytecode in (False, True):
    mode = "native code off" if bytecode else "as shipped"
    if what in ("all", "benchmarks"):
        suite = json.load(open(os.path.join(ROOT, "benchmarks/suite.json")))["benchmarks"]
        group(f"benchmarks, {mode}", [(b["name"], counted([sized(b)], bytecode)) for b in suite])
    if what in ("all", "examples"):
        names = sorted(glob.glob(os.path.join(ROOT, "examples/*.kp")) + [os.path.join(ROOT, "examples/modules/main.kp")])
        group(f"examples, {mode}", [(os.path.relpath(n, ROOT + "/examples"), counted([n], bytecode)) for n in names])
    if what in ("all", "http"):
        server = os.path.join(ROOT, "benchmarks/http/server.kp")
        group(f"http, {mode}", [
            (path, counted([server], bytecode, load=serve([path]), extra={"PORT": "18410"}))
            for path in ("/hello", "/json")
        ])
    if what not in ("all", "benchmarks", "examples", "http"):
        names = sorted(glob.glob(os.path.join(what, "*.kp")))
        group(f"{what}, {mode}", [(os.path.basename(n), counted([n], bytecode)) for n in names])
