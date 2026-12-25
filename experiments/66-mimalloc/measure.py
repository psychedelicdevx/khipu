"""measure.py cold|sustained <rounds> <build,build,...> [part of a name]...
measure.py threads <rounds> <build,build,...>

The programs of scripts/bench.py at one of their two sizes, wall time in ms and peak memory in MB.
`threads` opens 1,000 WebSockets, each with a thread of its own that builds and splits a text of
200 parts once and then sleeps, and prints the footprint of the server before, with all of them
asleep, ten seconds later, and ten seconds after they have hung up. The builds take turns, and a
round before the first is not counted. A build can be followed by settings: build+NAME=value.
"""

import ctypes
import json
import os
import resource
import socket
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "scripts"))
import bench

PORT = int(os.environ.get("PORT", "18566"))
libc = ctypes.CDLL(None)


def footprint(pid):
    info = (ctypes.c_uint64 * 64)()
    libc.proc_pid_rusage(pid, 0, ctypes.byref(info))
    return info[9] / 2**20


def parts(build):
    path, *settings = build.split("+")
    return os.path.abspath(path), dict(os.environ, **dict(setting.split("=") for setting in settings))


def spread(values):
    return f"{statistics.median(values):8.2f} ({min(values):.2f}-{max(values):.2f})"


def run(build, program):
    path, env = parts(build)
    start = time.perf_counter()
    child = subprocess.Popen([path, program], stdout=subprocess.PIPE, env=env)
    answer = child.stdout.read()
    _, status, usage = os.wait4(child.pid, 0)
    child.returncode = status
    if status:
        sys.exit(f"{build} {program} ended with {status}")
    return 1000 * (time.perf_counter() - start), usage.ru_maxrss / 2**20, answer


def suite(size, rounds, builds, names):
    ratios = {build: [] for build in builds}
    with open(os.path.join(ROOT, "benchmarks/suite.json")) as file:
        entries = [entry for entry in json.load(file)["benchmarks"] if not names or any(name in entry["name"] for name in names)]
    with tempfile.TemporaryDirectory() as folder:
        for entry in entries:
            with open(os.path.join(ROOT, f"benchmarks/{entry['path']}.kp")) as file:
                source = bench.with_size(file.read(), "kp", entry[size])
            program = os.path.join(folder, f"{entry['name']}.kp")
            with open(program, "w") as file:
                file.write(source)
            rows, answers = {build: [] for build in builds}, set()
            for at in range(rounds + 1):
                turn = at % len(builds)
                for build in builds[turn:] + builds[:turn]:
                    *numbers, answer = run(build, program)
                    answers.add(answer)
                    if at:
                        rows[build].append(numbers)
            if len(answers) != 1:
                sys.exit(f"{entry['name']}: answers differ")
            base = [statistics.median(column) for column in zip(*rows[builds[0]])]
            for build in builds:
                spent, memory = zip(*rows[build])
                ratio = statistics.median(spent) / base[0], statistics.median(memory) / base[1]
                ratios[build].append(ratio)
                print(f"{entry['name']:16} {os.path.basename(build):12} {spread(spent):30} {ratio[0]:6.3f} of the time   {spread(memory):26} {ratio[1]:5.2f} of the memory", flush=True)
    for build in builds:
        spent, memory = zip(*ratios[build])
        print(f"{size}, median of {len(entries)}: {os.path.basename(build):12} {statistics.median(spent):.3f} of the time, {statistics.median(memory):.3f} of the memory")


def threads(rounds, builds):
    resource.setrlimit(resource.RLIMIT_NOFILE, (4096, resource.getrlimit(resource.RLIMIT_NOFILE)[1]))
    rows = {build: [] for build in builds}
    for at in range(rounds):
        turn = at % len(builds)
        for build in builds[turn:] + builds[:turn]:
            path, env = parts(build)
            server = subprocess.Popen([path, os.path.join(HERE, "threads.kp")], env=env | {"PORT": str(PORT)}, stdout=subprocess.PIPE)
            try:
                server.stdout.readline()
                time.sleep(1)
                looks = [footprint(server.pid)]
                sockets = []
                for number in range(1000):
                    one = socket.create_connection(("127.0.0.1", PORT), timeout=60)
                    one.sendall(b"GET / HTTP/1.1\r\nhost: x\r\nupgrade: websocket\r\nconnection: upgrade\r\nsec-websocket-version: 13\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n")
                    head = b""
                    while b"\r\n\r\n" not in head:
                        head += one.recv(1)
                    assert head.startswith(b"HTTP/1.1 101"), head
                    text = f"{number:04}".encode()
                    one.sendall(bytes([0x81, 0x80 | len(text), 0, 0, 0, 0]) + text)
                    answer = one.recv(100)
                    assert answer[2:] == b"25201", answer
                    sockets.append(one)
                looks.append(footprint(server.pid))
                time.sleep(10)
                looks.append(footprint(server.pid))
                for one in sockets:
                    one.close()
                time.sleep(10)
                looks.append(footprint(server.pid))
                rows[build].append(looks)
            finally:
                server.kill()
                server.wait()
    for build in builds:
        print(f"{os.path.basename(build):12} " + "  ".join(f"{name} {spread(column)}" for name, column in zip(("before", "asleep", "10 s later", "gone 10 s"), zip(*rows[build]))), flush=True)


what, rounds, builds, names = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(","), sys.argv[4:]
if what == "threads":
    threads(rounds, builds)
else:
    suite(what, rounds, builds, names)
