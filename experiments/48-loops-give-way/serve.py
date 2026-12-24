"""How long small requests wait beside long ones.

    serve.py khipu[,khipu...] kind:size[:size...] ... [--seconds S] [--handlers N] [--tasks N]
             [--rounds N]

For each kind of calculation and each binary, starts server.kp, asks for as
many long answers as there are workers, and while they are worked on sends a
small request of each sort every few milliseconds, whether or not the earlier
ones have been answered. The calculation runs in the handler itself or in a
task that the handler spawns. A second size is for the second binary. Prints
the median and the worst time of each sort. With more than one round, the
server starts anew for each, the median is over all their small requests, the
worst of every round is printed, and how many of all waited over 20 ms.
"""

import http.client
import os
import socket
import statistics
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
SORTS = {"/small": "handler", "/small-new": "new task", "/small-waiting": "waiting task"}
CORES = os.cpu_count()


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def ask(port, path, times):
    start = time.perf_counter()
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=100)
    connection.request("GET", path)
    body = connection.getresponse().read()
    times.append((time.perf_counter() - start, body))
    connection.close()


def run(khipu, kind, size, path, count, sort, seconds):
    port = free_port()
    env = dict(os.environ, KIND=kind, SIZE=size, PORT=str(port))
    server = subprocess.Popen([khipu, os.path.join(HERE, "server.kp")], env=env, stdout=subprocess.PIPE)
    try:
        server.stdout.readline()
        time.sleep(0.1)
        for _ in range(20):
            ask(port, sort, [])
        long, small = [], []
        threads = [threading.Thread(target=ask, args=(port, path, long)) for _ in range(count)]
        for thread in threads:
            thread.start()
        time.sleep(0.1)
        asked, end = [], time.perf_counter() + seconds
        while time.perf_counter() < end:
            asked.append(threading.Thread(target=ask, args=(port, sort, small)))
            asked[-1].start()
            time.sleep(0.01)
        still = sum(thread.is_alive() for thread in threads)
        for thread in threads + asked:
            thread.join()
    finally:
        server.kill()
        server.wait()
    if len({body for _, body in long}) > 1:
        sys.exit("the long answers differ")
    return still, [t for t, _ in long], [1000 * t for t, _ in small]


def main():
    args = sys.argv[1:]
    options = {"--seconds": "0.5", "--handlers": str(2 * CORES), "--tasks": str(CORES), "--rounds": "1"}
    while len(args) > 1 and args[-2] in options:
        options[args[-2]] = args[-1]
        args = args[:-2]
    binaries, kinds = args[0].split(","), [k.split(":") for k in args[1:]]
    handlers, tasks, rounds = (int(options[o]) for o in ("--handlers", "--tasks", "--rounds"))
    cases = [("/long", handlers, "/small")] * (handlers > 0)
    cases += [("/long-task", tasks, sort) for sort in SORTS] * (tasks > 0)
    print(f"{'kind':6} {'long ones':12} {'small in':13} {'binary':10} {'long s':>7} {'left':>5} {'median ms':>10} {'worst ms':>9}")
    for name, *sizes in kinds:
        for path, count, sort in cases:
            for at, khipu in enumerate(binaries):
                size = sizes[min(at, len(sizes) - 1)]
                ran = [run(khipu, name, size, path, count, sort, float(options["--seconds"])) for _ in range(rounds)]
                still = min(one[0] for one in ran)
                long, small = (sum((one[at] for one in ran), []) for at in (1, 2))
                worst = " ".join(f"{max(one[2]):9.1f}" for one in ran)
                over = f"  over 20 ms: {sum(ms > 20 for ms in small)} of {len(small)}" if rounds > 1 else ""
                where = f"{count} {'handlers' if path == '/long' else 'tasks'}"
                print(
                    f"{name:6} {where:12} {SORTS[sort]:13} {os.path.basename(khipu):10} {statistics.median(long):7.2f} "
                    f"{still:5} {statistics.median(small):10.1f} {worst}{over}",
                    flush=True,
                )


main()
