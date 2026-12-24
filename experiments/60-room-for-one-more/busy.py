"""How long a small request waits while the other handlers are busy.

    busy.py khipu[,khipu...] kind:connections ... [--seconds S] [--rounds N] [--port P] [--wait S] [--aside 1]

For each kind (calculate, database, get, channel, or none) and each binary,
starts server.kp, keeps the given number of connections asking for the slow
answer without a pause, and sends a small request on a new connection every
10 ms, whether or not the earlier ones were answered. Prints the times of the
small requests in ms, how many answers of the slow kind came with which
status, or that the connection was cut, and the size of the server before the
load and at its largest. With --aside the small requests go to a second server
that does nothing else, which shows how much of their time is the machine's.
"""

import asyncio
import collections
import ctypes
import os
import socket
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
libc = ctypes.CDLL(None)


def footprint(pid):
    info = (ctypes.c_uint64 * 64)()
    return info[9] / 2**20 if libc.proc_pid_rusage(pid, 0, ctypes.byref(info)) == 0 else 0


async def ask(port, path, reader=None, writer=None):
    if writer is None:
        plain = socket.socket()
        plain.setblocking(False)
        try:
            await asyncio.get_running_loop().sock_connect(plain, ("127.0.0.1", port))
        except OSError:
            plain.close()
            raise
        reader, writer = await asyncio.open_connection(sock=plain)
    writer.write(f"GET {path} HTTP/1.1\r\nhost: x\r\n\r\n".encode())
    head = await reader.readuntil(b"\r\n\r\n")
    size = int(head.lower().split(b"content-length:")[1].split(b"\r\n")[0])
    await reader.readexactly(size)
    return int(head.split()[1]), reader, writer


async def slow(port, path, until, seen):
    pair = ()
    while time.perf_counter() < until:
        try:
            status, *pair = await ask(port, path, *pair)
        except (OSError, asyncio.IncompleteReadError):
            status, pair = "cut", ()
        seen[status] += 1
    if pair:
        pair[1].close()


async def small(port, times, seen):
    start = time.perf_counter()
    try:
        status, _, writer = await ask(port, "/small")
    except (OSError, asyncio.IncompleteReadError):
        seen["cut"] += 1
        return
    times.append(1000 * (time.perf_counter() - start))
    seen[status] += 1
    writer.close()


async def load(port, pid, kind, connections, seconds, aside=None):
    aside = aside or port
    for _ in range(20):
        await small(aside, [], collections.Counter())
    before = most = footprint(pid)
    times, seen, small_seen = [], collections.Counter(), collections.Counter()
    until = time.perf_counter() + seconds
    busy = [asyncio.create_task(slow(port, "/" + kind, until, seen)) for _ in range(connections)]
    asked = []
    while time.perf_counter() < until:
        asked.append(asyncio.create_task(small(aside, times, small_seen)))
        most = max(most, footprint(pid)) if len(asked) % 10 == 0 else most
        await asyncio.sleep(0.01)
    await asyncio.gather(*busy, *asked)
    return times, seen, small_seen, (before, max(most, footprint(pid)))


def start_slow(port, wait):
    backend = subprocess.Popen([sys.executable, os.path.join(HERE, "slow.py"), str(port), wait], stdout=subprocess.PIPE)
    assert backend.stdout.readline() == b"ready\n"
    return backend


def run(khipu, kind, connections, seconds, port, wait, aside):
    env = dict(os.environ, PORT=str(port), SLOW=str(port + 1))
    backend = start_slow(port + 1, wait)
    start = lambda env: subprocess.Popen([khipu, os.path.join(HERE, "server.kp")], env=env, stdout=subprocess.PIPE)
    servers = [start(env)] + ([start(env | {"PORT": str(port + 2)})] if aside else [])
    try:
        for server in servers:
            server.stdout.readline()
        time.sleep(0.4)
        return asyncio.run(load(port, servers[0].pid, kind, connections, seconds, port + 2 if aside else None))
    finally:
        for process in [*servers, backend]:
            process.kill()
        for process in [*servers, backend]:
            process.wait()


def main():
    args = sys.argv[1:]
    options = {"--seconds": "3", "--rounds": "1", "--port": "19600", "--wait": "0.5", "--aside": ""}
    while len(args) > 1 and args[-2] in options:
        options[args[-2]] = args[-1]
        args = args[:-2]
    binaries, port = args[0].split(","), int(options["--port"])
    print(f"{'kind':10} {'conns':>5} {'binary':12} {'p50':>8} {'p99':>8} {'worst':>8}  over 20 ms    MB before, most   slow answers / small answers")
    for kind, connections in (k.split(":") for k in args[1:]):
        for khipu in binaries:
            path, *knobs = khipu.split("+")
            os.environ.update(knob.split("=") for knob in knobs)
            times, seen, small_seen, sizes = [], collections.Counter(), collections.Counter(), []
            for _ in range(int(options["--rounds"])):
                one = run(os.path.abspath(path), kind, int(connections), float(options["--seconds"]), port, options["--wait"], options["--aside"])
                times += one[0]
                seen += one[1]
                small_seen += one[2]
                sizes.append(one[3])
            for knob in knobs:
                del os.environ[knob.split("=")[0]]
            times.sort()
            if not times:
                print(f"{kind:10} {connections:>5} {os.path.basename(path)}: no small request was answered, {dict(seen)} / {dict(small_seen)}", flush=True)
                continue
            at = lambda part: times[min(len(times) - 1, int(part * len(times)))]
            name = "+".join([os.path.basename(path), *(knob.split("=")[1] for knob in knobs)])
            print(
                f"{kind:10} {connections:>5} {name:12} {at(0.5):8.1f} {at(0.99):8.1f} {times[-1]:8.1f}  "
                f"{sum(t > 20 for t in times):4} of {len(times):4}  {max(s[0] for s in sizes):6.1f} {max(s[1] for s in sizes):6.1f}   {dict(seen)} / {dict(small_seen)}",
                flush=True,
            )


if __name__ == "__main__":
    main()
