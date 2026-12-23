"""measure.py time|memory <runs> <binary,binary,...> <program.kp>...
measure.py model <runs> <layout,layout,...> <model binary> <program>...
measure.py serve <runs> <binary,binary,...> </path>...

The first binary or layout is what the others are compared with. All take turns, and each
turn starts with another one. One round before the first is not counted."""

import os
import re
import signal
import statistics
import subprocess
import sys
import time
import urllib.request

PORT = "8128"


def run(command, tasks="4000"):
    start = time.perf_counter()
    child = subprocess.Popen(command, stdout=subprocess.PIPE, env=dict(os.environ, TASKS=tasks))
    output = child.stdout.read().decode()
    _, status, usage = os.wait4(child.pid, 0)
    if status != 0:
        sys.exit(f"{command} ended with status {status}")
    return (time.perf_counter() - start) * 1000, usage.ru_maxrss / 1024 / 1024, output


def serve(binary, path):
    url = f"http://127.0.0.1:{PORT}{path}"
    server = subprocess.Popen(
        [binary, "benchmarks/http/server.kp"],
        env=dict(os.environ, PORT=PORT),
        stdout=subprocess.DEVNULL,
    )
    try:
        for _ in range(100):
            try:
                answer = urllib.request.urlopen(url).read()
                break
            except OSError:
                time.sleep(0.05)
        load = ["wrk", "-t2", "-c50", "-d3s", url]
        report = subprocess.run(load, capture_output=True, text=True, check=True).stdout
        if "Non-2xx" in report:
            sys.exit(report)
    finally:
        server.send_signal(signal.SIGTERM)
        _, _, usage = os.wait4(server.pid, 0)
    rate = float(re.search(r"Requests/sec:\s+([\d.]+)", report)[1])
    return rate, usage.ru_maxrss / 1024 / 1024, answer


def rounds(runs, ways, once):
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
        sys.exit(f"answers differ: {answers}")
    return rows


def show(name, rows, column, unit, ratios):
    first = None
    for way, values in rows.items():
        values = [row[column] for row in values]
        middle = statistics.median(values)
        first = first or middle
        ratios.setdefault(way, []).append(middle / first)
        print(
            f"{name:14} {os.path.basename(way):10} {middle:9.2f} {unit} "
            f"({min(values):.2f} to {max(values):.2f})  {middle / first:.3f}",
            flush=True,
        )


def main():
    what, runs, ways = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(",")
    ratios = {}
    if what == "model":
        binary = sys.argv[4]

        def once(layout, program):
            _, memory, output = run([binary, layout, program])
            answer, elapsed = output.split()
            return float(elapsed), memory, answer

        for program in sys.argv[5:]:
            rows = rounds(runs, ways, lambda way: once(way, program))
            keep = program == "keep"
            show(program, rows, int(keep), "MB" if keep else "ms", ratios)
    elif what == "serve":
        for path in sys.argv[4:]:
            rows = rounds(runs, ways, lambda way: serve(way, path))
            show(path, rows, 0, "requests/s", ratios)
            show(path, rows, 1, "MB", {})
    else:
        for program in sys.argv[4:]:
            rows = rounds(runs, ways, lambda way: run([way, program]))
            show(os.path.basename(program), rows, int(what == "memory"), "MB" if what == "memory" else "ms", ratios)
    for way, values in ratios.items():
        print(f"median of the ratios, {os.path.basename(way)}: {statistics.median(values):.3f}")


main()
