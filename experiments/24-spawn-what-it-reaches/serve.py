"""serve.py <before> <after> <path> <rounds>

Serves benchmarks/http/server.kp with both binaries in turn and loads each with wrk for 3 seconds."""

import os
import re
import signal
import statistics
import subprocess
import sys
import time
import urllib.request

before, after, path, rounds = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
PORT = "8124"
url = f"http://127.0.0.1:{PORT}{path}"
rows = {before: [], after: []}
memory = {before: [], after: []}
answers = set()
for _ in range(rounds):
    for binary in (before, after):
        server = subprocess.Popen(
            [binary, "benchmarks/http/server.kp"],
            env=dict(os.environ, PORT=PORT),
            stdout=subprocess.DEVNULL,
        )
        for _ in range(100):
            try:
                answers.add(urllib.request.urlopen(url).read())
                break
            except OSError:
                time.sleep(0.05)
        report = subprocess.run(
            ["wrk", "-t2", "-c50", "-d3s", url], capture_output=True, text=True, check=True
        ).stdout
        if "Non-2xx" in report:
            sys.exit(report)
        rows[binary].append(float(re.search(r"Requests/sec:\s+([\d.]+)", report)[1]))
        server.send_signal(signal.SIGTERM)
        _, _, usage = os.wait4(server.pid, 0)
        memory[binary].append(usage.ru_maxrss / 1024 / 1024)
for binary in (before, after):
    values = rows[binary]
    print(
        f"{path} {os.path.basename(binary)}: {statistics.median(values):.0f} requests a second "
        f"({min(values):.0f} to {max(values):.0f}), peak {statistics.median(memory[binary]):.1f} MB"
    )
print("answers equal:", len(answers) == 1)
