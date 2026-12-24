"""measure.py documents <runs> <binary,binary,...> <folder with the documents>
measure.py programs <runs> <binary,binary,...> <program.kp>...
measure.py suite <runs> <binary,binary,...>
measure.py pages <runs> <binary,binary,...>

The first binary is what the others are compared with. They take turns, each round starts
with another one, and the round before the first is not counted."""

import http.client
import json
import os
import re
import signal
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PORT = "18442"
DOCUMENTS = {"records": 12, "deep": 12, "strings": 60, "numbers": 25, "body": 80_000}


def run(command, more):
    start = time.perf_counter()
    child = subprocess.Popen(command, stdout=subprocess.PIPE, env=dict(os.environ, **more))
    output = child.stdout.read()
    _, status, usage = os.wait4(child.pid, 0)
    if status != 0:
        sys.exit(f"{command} ended with status {status}")
    return (time.perf_counter() - start) * 1000, usage.ru_maxrss / 2**20, output


def serve(binary, path):
    server = subprocess.Popen([binary, "benchmarks/http/server.kp"], cwd=ROOT, env=dict(os.environ, PORT=PORT), stdout=subprocess.DEVNULL)
    try:
        for _ in range(100):
            try:
                http.client.HTTPConnection("127.0.0.1", int(PORT), timeout=1).connect()
                break
            except OSError:
                time.sleep(0.05)
        load = ["wrk", "-t2", "-c50", "-d3s", f"http://127.0.0.1:{PORT}{path}"]
        report = subprocess.run(load, capture_output=True, text=True, check=True).stdout
    finally:
        server.send_signal(signal.SIGTERM)
        _, _, usage = os.wait4(server.pid, 0)
    if "Non-2xx" in report:
        sys.exit(report)
    return 1e6 / float(re.search(r"Requests/sec:\s+([\d.]+)", report)[1]), usage.ru_maxrss / 2**20, b""


def compared(name, runs, ways, once):
    rows = {way: [] for way in ways}
    answers = set()
    for at in range(runs + 1):
        turn = at % len(ways)
        for way in ways[turn:] + ways[:turn]:
            *values, answer = once(way)
            answers.add(answer)
            if at > 0:
                rows[way].append(values)
    if len(answers) != 1:
        sys.exit(f"{name}: the answers differ")
    line, first, ratios = f"{name:15}", None, []
    for way in ways:
        times, memory = zip(*rows[way])
        found = statistics.median(times), statistics.median(memory)
        first = first or found
        ratios.append(first[0] / found[0])
        line += f" | {os.path.basename(way)} {found[0]:7.2f} ({min(times):.2f} to {max(times):.2f}) {ratios[-1]:.2f}x {found[1]:6.1f} MB"
    print(line, flush=True)
    return ratios


def sized(folder, entry):
    with open(os.path.join(ROOT, "benchmarks", entry["path"] + ".kp")) as found:
        source = found.read()
    if entry["sustained"] is not None:
        source = re.sub(r"^(let N = )\d+", lambda found: found[1] + str(entry["sustained"]), source, count=1, flags=re.M)
    path = os.path.join(folder, entry["name"] + ".kp")
    with open(path, "w") as out:
        out.write(source)
    return path


def main():
    what, runs, ways = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(",")
    if what == "documents":
        for program in ("parse", "write"):
            ratios = []
            for name, rounds in DOCUMENTS.items():
                more = {"DOCUMENT": os.path.join(sys.argv[4], name + ".json"), "ROUNDS": str(rounds)}
                command = os.path.join(HERE, program + ".kp")
                ratios.append(compared(f"{program} {name}", runs, ways, lambda way: run([way, command], more)))
            medians = [f"{statistics.median(column):.2f}x" for column in zip(*ratios)]
            print(f"{program}, median of the five: {' '.join(medians)}", flush=True)
    elif what == "pages":
        for path in ("/hello", "/json?a=1&b=two"):
            compared(path, runs, ways, lambda way: serve(way, path))
    elif what == "programs":
        for path in sys.argv[4:]:
            compared(os.path.basename(path)[:-3], runs, ways, lambda way: run([way, path], {}))
    else:
        with tempfile.TemporaryDirectory() as folder, open(os.path.join(ROOT, "benchmarks/suite.json")) as suite:
            for entry in json.load(suite)["benchmarks"]:
                path = sized(folder, entry)
                compared(entry["name"], runs, ways, lambda way: run([way, path], {}))


main()
