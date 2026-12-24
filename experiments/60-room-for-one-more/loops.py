"""Does a request stay fast after bursts of slow ones, when the handler has 12 loops?

    loops.py khipu

Asks one at a time before and after each of three bursts of 250 requests.
"""

import http.client
import os
import subprocess
import sys
import tempfile
import threading
import time

import busy

PORT, SLOW = 19646, 19647
LOOP = """fn f{0}(n: number) -> number {{
    let t = {0}
    let i = 0
    while i < n {{
        t = (t + i * 7) % 1000003
        i = i + 1
    }}
    return t
}}
"""
SERVE = """fn answer(request: Request) -> Response {{
    let t = {0}
    if request.path == "/slow" {{
        Http.get("http://127.0.0.1:{1}/")
    }}
    return Response.text("${{t}}")
}}
Http.serve({2}, answer)
"""


def ask(path, times):
    start = time.perf_counter()
    connection = http.client.HTTPConnection("127.0.0.1", PORT, timeout=60)
    try:
        connection.request("GET", path)
        connection.getresponse().read()
    except OSError:
        return
    times.append(1000 * (time.perf_counter() - start))


def alone(name):
    times = []
    for _ in range(300):
        ask("/", times)
    times.sort()
    at = lambda part: times[int(part * (len(times) - 1))]
    print(f"{name:14} median {at(0.5):.1f} ms, p90 {at(0.9):.1f}, worst {at(1):.1f}", flush=True)


with tempfile.TemporaryDirectory() as folder:
    program = os.path.join(folder, "loops.kp")
    with open(program, "w") as file:
        file.write("".join(LOOP.format(i) for i in range(12)))
        file.write(SERVE.format(" + ".join(f"f{i}(100000)" for i in range(12)), SLOW, PORT))
    backend = busy.start_slow(SLOW, "0.5")
    server = subprocess.Popen([os.path.abspath(sys.argv[1]), program], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    try:
        server.stdout.readline()
        time.sleep(0.5)
        alone("before")
        for turn in range(1, 4):
            burst = [threading.Thread(target=ask, args=("/slow", [])) for _ in range(250)]
            for thread in burst:
                thread.start()
            for thread in burst:
                thread.join()
            alone(f"after burst {turn}")
            time.sleep(22)
    finally:
        server.kill()
        backend.kill()
        server.wait()
        backend.wait()
