import os
import re
import socket
import subprocess
import sys
import time

rounds, seconds, names = int(sys.argv[1]), sys.argv[2], sys.argv[3].split(",")
UNITS = {"us": 1e-3, "ms": 1, "s": 1e3}
chosen = [(path, n) for path in ("/fast", "/task", "/four", "/slow", "/slow-task") for n in (1, 16, 256)]
if len(sys.argv) > 4:
    chosen = [(path, int(n)) for path, n in (part.split(":") for part in sys.argv[4].split(","))]
found = {}


def load(port, path, connections):
    threads = min(connections, 4)
    text = subprocess.run(["wrk", f"-t{threads}", f"-c{connections}", f"-d{seconds}s", "--latency",
                           f"http://127.0.0.1:{port}{path}"], capture_output=True, text=True).stdout
    time_of = lambda part: [float(n) * UNITS[u] for n, u in re.findall(rf"{part}%\s+([\d.]+)(us|ms|s)", text)][0]
    assert "Non-2xx" not in text and " 50%" in text, (path, connections, text)
    lost = sum(map(int, re.findall(r"(?:connect|read|write|timeout) (\d+)", text)))
    return time_of(50), time_of(99), float(re.search(r"Requests/sec:\s+([\d.]+)", text)[1]), lost


for turn in range(rounds):
    for name in names[:: -1 if turn % 2 else 1]:
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        khipu = os.path.join(os.environ["T"], f"khipu-{name}")
        server = subprocess.Popen([khipu, "server.kp"], env=dict(os.environ, PORT=str(port)), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            time.sleep(0.5)
            for path, connections in chosen:
                time.sleep(0.6)
                found.setdefault((path, connections), {}).setdefault(name, []).append(load(port, path, connections))
        finally:
            server.terminate()
            server.wait()
for (path, connections), row in found.items():
    for name, samples in row.items():
        cells = [f"{unit} {sorted(v)[len(v) // 2]:9.2f} ({min(v):.2f}-{max(v):.2f})" for unit, v in zip(("p50", "p99", "rps", "lost"), zip(*samples))]
        print(f"{path:10} {connections:3} {name:6}", " | ".join(cells))
