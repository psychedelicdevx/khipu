"""What a server holds when idle, in each of three bursts and a minute after each.

    memory.py khipu kind [--rounds N] [--port P]

The kind is one of busy.py's, such as get or database. A burst is 250 requests
at a time for three seconds. Prints the size of the process in MB, its threads,
and what vmmap says of its stacks and of the pages that the system's allocator
holds: used now, and freed but kept.
"""

import asyncio
import os
import subprocess
import sys
import time

import busy

args, options = sys.argv[1:], {"--rounds": "1", "--port": "19630"}
while len(args) > 1 and args[-2] in options:
    options[args[-2]] = args[-1]
    args = args[:-2]
khipu, kind = os.path.abspath(args[0]), args[1]
port = int(options["--port"])


def megabytes(text):
    return float(text[:-1]) / {"K": 1024, "M": 1, "G": 1 / 1024}[text[-1]]


def look(name, pid):
    size = busy.footprint(pid)
    told = subprocess.run(["vmmap", "--summary", str(pid)], capture_output=True, text=True).stdout
    lines = [line.split() for line in told.splitlines()]
    stack = next(line for line in lines if line[:1] == ["Stack"])
    zone = next((line for line in lines if line and line[0].startswith("DefaultMallocZone")), None)
    held = f"allocator: used {megabytes(zone[6]):6.1f}, kept {megabytes(zone[7]):6.1f}" if zone else ""
    threads = subprocess.run(["ps", "-M", str(pid)], capture_output=True, text=True).stdout.count("\n") - 1
    print(f"  {name:16} {size:7.1f} MB {threads:4} threads, stacks {megabytes(stack[3]) + megabytes(stack[4]):5.1f}, {held}", flush=True)


for turn in range(int(options["--rounds"])):
    print(f"{os.path.basename(khipu)} {kind}, run {turn + 1}")
    backend = busy.start_slow(port + 1, "0.5")
    env = dict(os.environ, PORT=str(port), SLOW=str(port + 1))
    server = subprocess.Popen([khipu, os.path.join(busy.HERE, "server.kp")], env=env, stdout=subprocess.PIPE)
    try:
        server.stdout.readline()
        time.sleep(2)
        look("idle", server.pid)
        for burst in range(1, 4):
            asyncio.run(busy.load(port, server.pid, kind, 250, 3))
            look(f"burst {burst}", server.pid)
            time.sleep(60)
            look("a minute later", server.pid)
    finally:
        server.kill()
        backend.kill()
        server.wait()
        backend.wait()
