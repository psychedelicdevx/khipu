"""measure.py programs <runs> <binary,binary,...> <program.kp>...
measure.py suite <runs> <binary,binary,...>
measure.py notes <runs> <binary,binary,...>
measure.py pages <runs> <binary,binary,...>
measure.py appends <runs> <binary,binary,...>

Time and peak memory. The binaries take turns, each round starts with another one, and the
round before the first is not counted. Memory is what is above an empty program."""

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

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PORT = 18441
EMPTY = os.path.join(ROOT, "benchmarks/startup/empty.kp")


def run(command):
    start = time.perf_counter()
    child = subprocess.Popen(command, stdout=subprocess.PIPE)
    output = child.stdout.read()
    _, status, usage = os.wait4(child.pid, 0)
    if status != 0:
        sys.exit(f"{command} ended with status {status}")
    return (time.perf_counter() - start) * 1000, usage.ru_maxrss / 2**20, output


def serve(binary, program, load):
    server = subprocess.Popen([binary, program], env=dict(os.environ, PORT=str(PORT)), stdout=subprocess.DEVNULL)
    try:
        for _ in range(100):
            try:
                http.client.HTTPConnection("127.0.0.1", PORT, timeout=1).connect()
                break
            except OSError:
                time.sleep(0.05)
        value = load()
    finally:
        server.send_signal(signal.SIGTERM)
        _, _, usage = os.wait4(server.pid, 0)
    return value, usage.ru_maxrss / 2**20, b""


def post(count):
    link = http.client.HTTPConnection("127.0.0.1", PORT, timeout=60)
    start = time.perf_counter()
    for i in range(count):
        link.request("POST", "/notes", f"note number {i}, buy more cotton for the loom")
        if link.getresponse().read()[:6] != b'{"coun':
            sys.exit("a note was not saved")
    link.request("GET", "/notes")
    link.getresponse().read()
    return (time.perf_counter() - start) * 1000


def wrk(path):
    report = subprocess.run(
        ["wrk", "-t2", "-c50", "-d3s", f"http://127.0.0.1:{PORT}{path}"], capture_output=True, text=True, check=True
    ).stdout
    if "Non-2xx" in report:
        sys.exit(report)
    return 1e6 / float(re.search(r"Requests/sec:\s+([\d.]+)", report)[1])


def sized(folder, entry):
    source = open(os.path.join(ROOT, "benchmarks", entry["path"] + ".kp")).read()
    if entry["sustained"] is not None:
        source = re.sub(r"^(let N = )\d+", lambda found: found[1] + str(entry["sustained"]), source, count=1, flags=re.M)
    path = os.path.join(folder, entry["name"] + ".kp")
    open(path, "w").write(source)
    return path


def compared(name, runs, ways, once, empty=None):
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
    line = f"{name:14}"
    found = []
    for way in ways:
        times, memory = zip(*rows[way])
        above = [value - (empty[way] if empty else 0) for value in memory]
        found.append((statistics.median(times), statistics.median(above)))
        first = found[0]
        line += (
            f" | {os.path.basename(way)} {found[-1][0]:7.2f} ({min(times):.2f} to {max(times):.2f}) {found[-1][0] / first[0]:.3f}"
            f"  {found[-1][1]:6.2f} MB ({min(above):.2f} to {max(above):.2f}) {found[-1][1] / (first[1] or 1):.3f}"
        )
    print(line, flush=True)
    return found


def main():
    what, runs, ways = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(",")
    if what == "pages":
        for path in ("/hello", "/json?a=1&b=two"):
            compared(path, runs, ways, lambda way: serve(way, "benchmarks/http/server.kp", lambda: wrk(path)))
        return
    if what == "notes":
        with tempfile.NamedTemporaryFile("w", suffix=".kp") as moved:
            source = open(os.path.join(ROOT, "examples/web/server.kp")).read()
            moved.write(source.replace("Http.serve(8080,", f"Http.serve({PORT},"))
            moved.flush()
            idle = compared("no notes", runs, ways, lambda way: serve(way, moved.name, lambda: post(1)))
            idle = {way: values[1] for way, values in zip(ways, idle)}
            compared("notes", runs, ways, lambda way: serve(way, moved.name, lambda: post(NOTES)), idle)
        return
    empty = compared("empty", max(runs, 5), ways, lambda way: run([way, EMPTY]))
    empty = {way: values[1] for way, values in zip(ways, empty)}
    with tempfile.TemporaryDirectory() as folder:
        programs = []
        if what == "suite":
            for entry in json.load(open(os.path.join(ROOT, "benchmarks/suite.json")))["benchmarks"]:
                programs.append(sized(folder, entry))
        elif what == "appends":
            for count in (1_000_000, 2_000_000, 4_000_000):
                path = os.path.join(folder, f"{count}.kp")
                open(path, "w").write(f'let text = ""\nfor i in range({count}) {{\n    text = text + "ab"\n}}\nprint(text.len())\n')
                programs.append(path)
        else:
            programs = sys.argv[4:]
        ratios = []
        for path in programs:
            found = compared(os.path.basename(path)[:-3], runs, ways, lambda way: run([way, path]), empty)
            ratios.append([(time / found[0][0], memory / (found[0][1] or 1)) for time, memory in found])
        for at, way in enumerate(ways):
            times, memory = zip(*(row[at] for row in ratios))
            print(f"median, {os.path.basename(way)}: time {statistics.median(times):.3f}, memory {statistics.median(memory):.3f}")


NOTES = 20_000
if __name__ == "__main__":
    main()
