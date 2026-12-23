import json, os, re, statistics, subprocess, sys, tempfile, time

BINARY = os.path.abspath(sys.argv[1])
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
WAYS = {"as it is": {}, "no tracking": {"NO_TRACK": "1"}, "counts twice": {"TWICE": "1"}}
ROUNDS = 9
OUT = tempfile.mkdtemp()


def show(name, taken, unit):
    base = statistics.median(taken["as it is"])
    for way, values in taken.items():
        middle = statistics.median(values)
        print(f"{name:14} {way:13} {middle:9.1f} {unit}  {min(values):.1f}-{max(values):.1f}  {100 * (middle / base - 1):+.1f}%")


def programs(names):
    suite = {b["name"]: b for b in json.load(open(ROOT + "/benchmarks/suite.json"))["benchmarks"]}
    for name in names:
        source = open(f"{ROOT}/benchmarks/{suite[name]['path']}.kp").read()
        path = f"{OUT}/{name}.kp"
        open(path, "w").write(re.sub(r"^let N = \d+", f"let N = {suite[name]['sustained']}", source, count=1, flags=re.M))
        taken, printed = {way: [] for way in WAYS}, set()
        for _ in range(ROUNDS):
            for way, switch in WAYS.items():
                start = time.perf_counter()
                out = subprocess.run([BINARY, path], env={**os.environ, "NO_NATIVE": "1", **switch}, capture_output=True, check=True)
                taken[way].append(1000 * (time.perf_counter() - start))
                printed.add(out.stdout)
        assert len(printed) == 1, name
        show(name, taken, "ms")


def http(route):
    taken = {way: [] for way in WAYS}
    for _ in range(ROUNDS):
        for way, switch in WAYS.items():
            server = subprocess.Popen([BINARY, "benchmarks/http/server.kp"], cwd=ROOT, env={**os.environ, "PORT": "18420", **switch})
            time.sleep(0.4)
            out = subprocess.run(["wrk", "-t2", "-c32", "-d2s", f"http://127.0.0.1:18420{route}"], capture_output=True, text=True).stdout
            server.terminate()
            server.wait()
            assert "Non-2xx" not in out, out
            taken[way].append(float(re.search(r"Requests/sec:\s*([\d.]+)", out)[1]))
    show(route, taken, "requests/s")


if sys.argv[2].startswith("/"):
    http(sys.argv[2])
else:
    programs(sys.argv[2:])
