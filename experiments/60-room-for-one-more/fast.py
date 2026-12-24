"""Requests a second and processor time for each request of fast handlers.

    fast.py rounds seconds khipu,khipu... [server.kp] [route,route...] [connections,connections...]

The binaries take turns, forwards and backwards. Prints the median and the
range, and the first binary's median divided by it for the processor time.
"""

import os
import re
import statistics
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
rounds, seconds, binaries = int(sys.argv[1]), sys.argv[2], sys.argv[3].split(",")
program = os.path.abspath(sys.argv[4]) if len(sys.argv) > 4 else "benchmarks/http/server.kp"
routes = (sys.argv[5] if len(sys.argv) > 5 else "/hello,/json").split(",")
loads = (sys.argv[6] if len(sys.argv) > 6 else "1,16,256").split(",")
PORT = "19620"
UNITS = {"us": 1e-3, "ms": 1, "s": 1e3}


def turn(khipu, route, connections):
    khipu, *knobs = khipu.split("+")
    env = dict(os.environ, PORT=PORT, **dict(knob.split("=") for knob in knobs))
    server = subprocess.Popen([os.path.abspath(khipu), program], cwd=ROOT, env=env, stdout=subprocess.PIPE)
    try:
        server.stdout.readline()
        time.sleep(0.3)
        text = subprocess.run(
            ["wrk", f"-t{min(int(connections), 4)}", f"-c{connections}", f"-d{seconds}s", "--latency", f"http://127.0.0.1:{PORT}{route}"],
            capture_output=True, text=True,
        ).stdout
        threads = len(subprocess.run(["ps", "-M", str(server.pid)], capture_output=True, text=True).stdout.splitlines()) - 1
    finally:
        server.terminate()
        used = os.wait4(server.pid, 0)[2]
        server.returncode = 0
    assert "Non-2xx" not in text and "Socket errors" not in text, text
    done = int(re.search(r"(\d+) requests in", text)[1])
    late, unit = re.search(r"99%\s+([\d.]+)(us|ms|s)", text).groups()
    rate = float(re.search(r"Requests/sec:\s*([\d.]+)", text)[1])
    return rate / 1e3, 1e6 * (used.ru_utime + used.ru_stime) / done, float(late) * UNITS[unit], threads


for route in routes:
    for connections in loads:
        taken = {khipu: [] for khipu in binaries}
        for at in range(rounds):
            for khipu in binaries[:: -1 if at % 2 else 1]:
                taken[khipu].append(turn(khipu, route, connections))
        base = [statistics.median(column) for column in zip(*taken[binaries[0]])]
        for khipu in binaries:
            columns = list(zip(*taken[khipu]))
            middle = [statistics.median(column) for column in columns]
            cells = [f"{what} {m:7.2f} ({min(c):.2f}-{max(c):.2f})" for what, m, c in zip(("k req/s", "cpu us", "p99 ms"), middle, columns)]
            print(f"{route:7} {connections:>3} {os.path.basename(khipu):12} {' | '.join(cells)} | {middle[0] / base[0]:.3f}x, cpu {middle[1] / base[1]:.3f}x | threads {max(columns[3])}", flush=True)
