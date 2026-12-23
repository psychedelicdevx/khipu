import json, os, re, statistics, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
KHIPU, PREDICT, WORK = sys.argv[2], sys.argv[3], Path(sys.argv[4])
SUITE = json.loads((ROOT / "benchmarks/suite.json").read_text())["benchmarks"]
REDUCTIONS = "total,sum,inside,acc,count"
ALIAS = {"closures": "next=counter"}


def source(bench, size):
    text = (ROOT / f"benchmarks/{bench['path']}.kp").read_text()
    if size:
        text = re.sub(r"^(let N = )\d+", rf"\g<1>{bench[size]}", text, count=1, flags=re.M)
    if bench["name"] == "parallel":
        text = text.replace("    send(results, total)", "    return total").replace("    spawn(crunch, seed)", "    sum = sum + crunch(seed)")
        text = re.sub(r"let sum = 0\nfor _ in .*?\n}\n", "", text, flags=re.S).replace("let results = channel()", "let sum = 0")
    if bench["name"] == "matrix":
        make, rest = text.split("\n}\n", 1)
        for old, new in [("i", "r"), ("j", "c"), ("row", "line")]:
            make = re.sub(rf"\b{old}\b", new, make)
        text = make + "\n}\n" + rest
    path = WORK / f"{bench['name']}-{size}.kp"
    path.write_text(text)
    return path


def run(path, mode=None, out=None):
    env = dict(os.environ, **({"KHIPU_TRACE": mode, "KHIPU_TRACE_OUT": str(out)} if mode else {}))
    start = time.perf_counter()
    done = subprocess.run([KHIPU, str(path)], env=env, capture_output=True, text=True, check=True)
    return time.perf_counter() - start, done.stdout


benches = [b for b in SUITE if b.get("cold") and (not sys.argv[5:] or b["name"] in sys.argv[5:])]
if sys.argv[1] == "trace":
    for bench in benches:
        path = source(bench, "cold")
        plain = run(path)[1]
        assert run(path, "loops", WORK / f"{bench['name']}.loops")[1] == plain
if sys.argv[1] == "time":
    for bench in benches:
        took = run(source(bench, "sustained"), "time", WORK / f"{bench['name']}.times")[0]
        print(bench["name"], f"{took:.2f} s", flush=True)
        (WORK / f"{bench['name']}.took").write_text(str(took))
if sys.argv[1] == "native":
    empty = ROOT / "benchmarks/startup/empty.kp"
    paths = {b["name"]: source(b, "sustained") for b in benches} | {"empty": empty}
    seen = {name: [] for name in paths}
    for _ in range(7):
        for name, path in paths.items():
            seen[name].append(1000 * run(path)[0])
    for name, ms in seen.items():
        print(f"{name:14} {statistics.median(ms):6.1f} ms  {min(ms):.1f}-{max(ms):.1f}")
    (WORK / "native.json").write_text(json.dumps({name: statistics.median(ms) for name, ms in seen.items()}))
if sys.argv[1] == "report":
    native = json.loads((WORK / "native.json").read_text())
    pools = {}
    for bench in benches:
        name = bench["name"]
        text = subprocess.run([PREDICT, WORK / f"{name}.loops", WORK / f"{name}.times", source(bench, "sustained"), REDUCTIONS, ALIAS.get(name, "-")],
                              capture_output=True, text=True, check=True).stdout
        print(f"== {name}\n{text}")
        shares = [float(x) for x in text.splitlines()[-1].split()[1:]]
        if shares[0] == 0:
            continue
        weights = {"bytecode": float((WORK / f"{name}.took").read_text()), "native": max(native[name] - native["empty"], 0), "equal": 1 / shares[0]}
        for group in ["cpu", "all"] if bench["path"].startswith("cpu/") else ["all"]:
            for weight, value in weights.items():
                pools.setdefault((group, weight), []).append([value * s for s in shares])
    print("share of loop time in predictable loops:  line  line, no push  second differences  line and reductions")
    for (group, weight), rows in pools.items():
        sums = [sum(column) for column in zip(*rows)]
        print(f"{group:4} {weight:9} {len(rows):2} programs " + "  ".join(f"{100 * s / sums[0]:6.1f}%" for s in sums[1:]))
