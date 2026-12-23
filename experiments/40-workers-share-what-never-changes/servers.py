"""servers.py memory <rounds> <server.kp> <workers,...> <rows,...> <binary>...
servers.py speed <rounds> <server.kp> <rows> <route,...> <binary>...
servers.py start <rounds> <server.kp> <workers,...> <rows,...> <binary>...

Binaries take turns, and so do the counts of workers and rows. The number of workers is only
heard by a build changed with instrument.py, and 0 leaves it alone. Every server listens on
127.0.0.1 for this script only and is stopped by the process id it was started with."""

import ctypes
import http.client
import itertools
import os
import random
import re
import signal
import statistics
import subprocess
import sys
import time

PORT = int(os.environ.get("LOAD_PORT", "18540"))
SECONDS = 1
libc = ctypes.CDLL(None)


def footprint(pid):
    info = (ctypes.c_uint64 * 64)()
    assert libc.proc_pid_rusage(pid, 0, ctypes.byref(info)) == 0
    return info[9] / 1024 / 1024


def get(route):
    connection = http.client.HTTPConnection("127.0.0.1", PORT, timeout=30)
    connection.request("GET", route)
    body = connection.getresponse().read()
    connection.close()
    return body


class Server:
    def __init__(self, binary, program, workers, rows):
        env = dict(os.environ, PORT=str(PORT), ROWS=str(rows))
        if workers:
            env["KHIPU_WORKERS"] = str(workers)
        self.began = time.perf_counter()
        self.child = subprocess.Popen(
            [binary, program], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE
        )

    def __enter__(self):
        for _ in range(20000):
            try:
                self.first = get("/1")
                self.started = (time.perf_counter() - self.began) * 1000
                return self
            except OSError:
                time.sleep(0.001)
        raise SystemExit("the server did not start")

    def __exit__(self, *_):
        self.child.send_signal(signal.SIGTERM)
        self.told = self.child.stderr.read().decode()
        _, _, self.usage = os.wait4(self.child.pid, 0)
        self.child.returncode = 0


def load(route, seconds, connections=40):
    report = subprocess.run(
        ["wrk", "-t2", f"-c{connections}", f"-d{seconds}s", f"http://127.0.0.1:{PORT}{route}"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    assert "Socket errors" not in report, report
    refused = re.search(r"Non-2xx or 3xx responses: (\d+)", report)
    if refused:
        done = int(re.search(r"(\d+) requests in", report)[1])
        print(f"{route}: {refused[1]} of {done} requests failed", flush=True)
        assert int(refused[1]) < done / 100, report
    return float(re.search(r"Requests/sec:\s+([\d.]+)", report)[1])


def show(label, values, unit):
    print(f"{label:44} {statistics.median(values):10.2f} {unit} ({min(values):.2f}-{max(values):.2f})", flush=True)


def main():
    what, rounds, program = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    taken = {}

    def add(key, value):
        taken.setdefault(key, []).append(value)

    if what == "speed":
        rows, routes, binaries = sys.argv[4], sys.argv[5].split(","), sys.argv[6:]
        for at in range(rounds):
            for binary in binaries[at % len(binaries):] + binaries[: at % len(binaries)]:
                for route in routes:
                    with Server(binary, program, 0, rows) as server:
                        rate = load(route, SECONDS)
                    add((route, os.path.basename(binary)), rate)
        for (route, name), values in sorted(taken.items()):
            show(f"{route} {name}", values, "requests/s")
        return
    workers, rows, binaries = sys.argv[4].split(","), sys.argv[5].split(","), sys.argv[6:]
    ways = list(itertools.product(rows, workers, binaries))
    answers = {}
    for at in range(rounds):
        random.Random(at).shuffle(ways)
        for way in ways:
            count, crew, binary = way
            with Server(binary, program, int(crew), count) as server:
                assert answers.setdefault(count, server.first) == server.first
                time.sleep(0.3)
                if what == "memory":
                    add((*way, "1 started"), footprint(server.child.pid))
                    load("/3", SECONDS)
                    add((*way, "2 one row read"), footprint(server.child.pid))
                    load("/all", SECONDS)
                    add((*way, "3 every row read"), footprint(server.child.pid))
            if what == "start":
                add((*way, "first answer"), server.started)
                for kind in ("pack", "unpack"):
                    times = [int(n) / 1000 for n in re.findall(rf"^{kind} (\d+)", server.told, re.M)]
                    if times:
                        add((*way, f"{kind}, one"), statistics.median(times))
                        add((*way, f"{kind}, all"), sum(times))
    for (count, crew, binary, name), values in sorted(taken.items(), key=lambda item: (int(item[0][0]), int(item[0][1]), item[0][3], item[0][2])):
        show(f"{count} rows {crew} workers {name} {os.path.basename(binary)}", values, "MB" if what == "memory" else "ms")


main()
