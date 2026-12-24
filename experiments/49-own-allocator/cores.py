"""Programs and a server that allocate on every core. Wall time and system time.

python3 cores.py programs ROUNDS BUILD,BUILD [NAME...]
python3 cores.py serve ROUNDS BUILD,BUILD ["/json 256"...]
"""

import collections
import os
import re
import signal
import statistics
import subprocess
import sys
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PORT = os.environ.get("PORT", "18549")
broken = collections.Counter()


def program(name):
    def once(build):
        start = time.perf_counter()
        child = subprocess.Popen([build, name], stdout=subprocess.PIPE)
        answer = child.stdout.read()
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = status
        if status:
            sys.exit(f"{build} {name} ended with {status}")
        return 1000 * (time.perf_counter() - start), 1000 * usage.ru_stime, usage.ru_maxrss / 2**20, answer

    return once


def load(path, connections):
    def once(build):
        url = f"http://127.0.0.1:{PORT}{path}"
        server = subprocess.Popen([build, os.path.join(HERE, "server.kp")], env=dict(os.environ, PORT=PORT), stdout=subprocess.DEVNULL)
        try:
            for _ in range(100):
                try:
                    answer = urllib.request.urlopen(url).read()
                    break
                except OSError:
                    time.sleep(0.02)
            command = ["wrk", f"-t{min(2, connections)}", f"-c{connections}", "-d2s", url]
            out = subprocess.run(command, capture_output=True, text=True).stdout
        finally:
            server.send_signal(signal.SIGTERM)
            _, _, usage = os.wait4(server.pid, 0)
            server.returncode = 0
        if "Non-2xx" in out:
            sys.exit(out)
        broken[build] += sum(map(int, re.findall(r"(?:connect|read|write|timeout) (\d+)", out)))
        done = int(re.search(r"(\d+) requests in", out)[1])
        return 2e6 / done, 1e6 * usage.ru_stime / done, usage.ru_maxrss / 2**20, answer

    return once


def compare(name, rounds, builds, once):
    rows = {build: [] for build in builds}
    answers = set()
    for at in range(rounds + 1):
        turn = at % len(builds)
        for build in builds[turn:] + builds[:turn]:
            *numbers, answer = once(os.path.abspath(build))
            answers.add(answer)
            if at:
                rows[build].append(numbers)
    if len(answers) != 1:
        sys.exit(f"{name}: answers differ")
    first = None
    for build in builds:
        wall, system, memory = zip(*rows[build])
        middle = statistics.median(wall)
        first = first or middle
        spread = f"{middle:8.2f} ({min(wall):.2f}-{max(wall):.2f})"
        print(f"{name:12} {os.path.basename(build):9} {spread:30} {first / middle:5.2f}x  system {statistics.median(system):8.2f}  memory {statistics.median(memory):7.1f}  socket errors {broken.pop(os.path.abspath(build), 0)}", flush=True)


def main():
    what, rounds, builds, only = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(","), sys.argv[4:]
    if what == "programs":
        paths = {name: os.path.join(HERE, f"{name}.kp") for name in ("churn", "large", "passed")}
        paths["parallel"] = os.path.join(ROOT, "benchmarks/concurrency/parallel.kp")
        for name, path in paths.items():
            if not only or name in only:
                compare(name, rounds, builds, program(path))
    else:
        for path in ("/json", "/page"):
            for connections in (1, 16, 256):
                name = f"{path} {connections}"
                if not only or name in only:
                    compare(name, rounds, builds, load(path, connections))


main()
