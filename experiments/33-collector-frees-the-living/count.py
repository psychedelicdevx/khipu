import json, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
BINARY, ANALYZE, OUT = (os.path.abspath(path) for path in sys.argv[1:4])


def clean():
    for name in os.listdir(OUT):
        if name.startswith("trace."):
            os.remove(os.path.join(OUT, name))


def analyzed():
    paths = sorted(os.path.join(OUT, n) for n in os.listdir(OUT) if re.fullmatch(r"trace\.\d+", n))
    lines = subprocess.run([ANALYZE, *paths], capture_output=True, text=True, check=True).stdout.splitlines()
    return [json.loads(line) for line in lines]


def environment(**extra):
    return {**os.environ, "TRACE": os.path.join(OUT, "trace"), "TRACE_BYTECODE": "1", **extra}


def run(path, **extra):
    clean()
    done = subprocess.run([BINARY, path], cwd=ROOT, env=environment(**extra), capture_output=True, text=True, timeout=300)
    plain = subprocess.run([BINARY, path], cwd=ROOT, env={**os.environ, **extra}, capture_output=True, text=True, timeout=300)
    if done.returncode or done.stdout != plain.stdout:
        sys.exit(f"{path}: {done.stderr or 'another output'}")
    return analyzed()


def pooled(rows):
    out = {"peak": 0, "values": 0, "every_record": 0, "room": 0, "blocks": 0, "total": 0, "end": 0, "stretch_worst": 0, "groups": {}, "depth": {}, "stretch": 0, "origins": []}
    for row in rows:
        for key in ("peak", "values", "every_record", "room", "blocks", "total", "end"):
            out[key] += row[key]
        for name, held in row["groups"].items():
            out["groups"][name] = out["groups"].get(name, 0) + held
        out["stretch"] += row["stretch"]["bytes"]
        out["origins"] += row["origins"]
        for depth, found in row["depth"].items():
            into = out["depth"].setdefault(depth, {})
            for key, value in found.items():
                if key in ("worst", "largest"):
                    into[key] = max(into.get(key, 0), value)
                elif key != "policy":
                    into[key] = into.get(key, 0) + value
    out["stretch_worst"] = max(row["stretch"]["worst"] for row in rows)
    out["origins"].sort(key=lambda row: -row[4])
    return out


def show(name, row):
    whole = max(row["peak"], 1)
    share = lambda part: f"{100 * part / whole:5.1f}"
    last = row["depth"]["all"]
    groups = row["groups"]
    print(
        f"{name:16} {row['peak']:>9} {row['values']:>6} | {share(groups.get('computable', 0))} {share(groups.get('changed', 0))}"
        f" {share(groups.get('input', 0))} {share(groups.get('copied', 0))} {share(groups.get('other: input gone', 0))} {share(groups.get('other', 0))} |"
        f" {' '.join(share(row['depth'][d]['together']) for d in ('1', '2', '4', '8', 'all'))} |"
        f" {' '.join(share(row['depth'][d]['net']) for d in ('1', '2', '4', '8', 'all'))} |"
        f" {share(row['every_record'])} | {100 * last['work'] / row['total']:7.1f} {100 * last['worst'] / row['total']:7.2f} {last['makers']:>6} |"
        f" {share(row['stretch'])} {100 * row['stretch_worst'] / row['total']:6.1f} |"
        f" {share(last['largest'])} {share(row['room'])} {share(row['blocks'])}"
    )


def title(text):
    print(f"\n{text}\n{'':16} {'bytes':>9} {'values':>6} |  comp  chgd input  copy  gone other |  drop at 1, 2, 4, 8, all      |"
          f"  net at 1, 2, 4, 8, all       | every |  work%  worst% makers | stretch worst% | largest room strings")


def sized(bench):
    source = open(os.path.join(ROOT, "benchmarks", bench["path"] + ".kp")).read()
    path = os.path.join(OUT, bench["name"] + ".kp")
    size = SMALL.get(bench["name"], bench.get("cold"))
    if size is not None:
        source = re.sub(r"^let N = \d+", f"let N = {size}", source, count=1, flags=re.M)
    open(path, "w").write(source)
    return path


SMALL = {"fib": 20, "loop": 100000, "records": 20000, "closures": 50000, "locals": 100000, "globals": 100000,
         "record_access": 100000, "struct_access": 100000, "strings": 20000, "calls": 30000}
ROW = 64 + 1024
KNOWN = {
    "pure": lambda r: r["groups"]["computable"] - 100 * ROW in (0, 64, 128)
    and r["depth"]["1"]["net"] == 100 * (ROW - 64),
    "changed": lambda r: r["groups"]["changed"] >= 100 * ROW and r["groups"].get("computable", 0) <= 192,
    "input": lambda r: r["groups"]["input"] > 0.9 * r["peak"] and r["depth"]["all"]["net"] == 0,
    "gone": lambda r: r["groups"]["other: input gone"] > 0.9 * r["peak"] and r["depth"]["all"]["net"] > 0
    and r["depth"]["all"]["together"] <= 192,
    "writes": lambda r: r["groups"]["other"] == 100 * ROW and r["groups"].get("computable", 0) <= 192,
    "chain": lambda r: r["depth"]["1"]["alone"] // ROW == 100 and r["depth"]["1"]["together"] // ROW == 50
    and r["depth"]["2"]["together"] // ROW in (66, 67) and r["depth"]["all"]["together"] // ROW == 100,
    "thrown": lambda r: r["depth"]["8"]["together"] // ROW == 1 and r["depth"]["all"]["together"] // ROW == 2
    and r["depth"]["all"]["net"] < ROW,
    "spoiled": lambda r: r["groups"]["other"] == 100 * ROW,
    "field": lambda r: r["groups"]["computable"] >= 100 * ROW,
    "variable": lambda r: 100 * (ROW - 80) <= r["depth"]["1"]["net"] <= 100 * (ROW - 80) + 16,
}

if __name__ == "__main__":
    os.makedirs(OUT, mode=0o700, exist_ok=True)
    what = sys.argv[4]
    results = {}
    if what == "known":
        title("known answers")
        for name, right in KNOWN.items():
            row = pooled(run(os.path.join(HERE, "known", name + ".kp")))
            show(name, row)
            print("  as expected" if right(row) else f"  NOT AS EXPECTED {json.dumps(row)}")
    if what == "programs":
        lines = [f"city-{i * 7919 % 211},{i // 211},{i * 31 % 40},{i * 31 % 40 - i * 17 % 23}" for i in range(5000)]
        open(os.path.join(OUT, "readings.csv"), "w").write("\n".join(lines) + "\n")
        suite = json.load(open(os.path.join(ROOT, "benchmarks/suite.json")))["benchmarks"]
        title("programs")
        for bench in suite:
            results[bench["name"]] = pooled(run(sized(bench)))
            show(bench["name"], results[bench["name"]])
        for name in ("derived", "readings", "orders"):
            results[name] = pooled(run(os.path.join(HERE, name + ".kp"), READINGS=os.path.join(OUT, "readings.csv")))
            show(name, results[name])
        json.dump(results, open(os.path.join(OUT, "programs.json"), "w"))
    clean()
