"""measure.py programs|suite <runs> <binary,binary,...> [part of a name]...
measure.py serve <runs> <binary,binary,...> </path>...
measure.py share <binary>
measure.py watch <binary,binary,...> <seconds of load> <seconds between looks>

The builds take turns, each round starts with another one, and one round before the first is
not counted. The first build is what the others are compared with: a ratio over 1 is faster,
and a memory ratio over 1 is more memory. With CYCLES=1 the processor's cycles are counted in
place of the time, in millions. `watch` writes down the memory a server holds under load and
twenty seconds after it. `share` asks the sampler of macOS how much of each
program's time is in the allocator, with the last loop thirty times as long."""

import ctypes
import json
import os
import re
import signal
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
VALUES = os.path.join(ROOT, "experiments/28-eight-byte-values")
PROGRAMS = [os.path.join(VALUES, f"{name}.kp") for name in ("tree", "inventory", "words", "json")]
TEXTS = os.path.join(ROOT, "experiments/43-builtins-read-in-place")
PROGRAMS += [os.path.join(TEXTS, f"{name}.kp") for name in ("page", "slugs", "table")]
PORT = os.environ.get("PORT", "18549")
ALLOCATOR = re.compile(r"malloc|free|realloc|alloc::alloc|nanov2|xzm_|tiny_|szone|platform_memset|madvise|mach_absolute_time|rust_dealloc|rust_alloc")


def spread(values):
    return f"{statistics.median(values):8.2f} ({min(values):.2f}-{max(values):.2f})"


def suite(folder):
    with open(os.path.join(ROOT, "benchmarks/suite.json")) as file:
        for entry in json.load(file)["benchmarks"]:
            with open(os.path.join(ROOT, f"benchmarks/{entry['path']}.kp")) as program:
                first, rest = program.read().split("\n", 1)
            if first.startswith("let N = "):
                first = f"let N = {entry['sustained']}"
            path = os.path.join(folder, f"{entry['name']}.kp")
            with open(path, "w") as program:
                program.write(f"{first}\n{rest}")
            yield path


def run(binary, program):
    start = time.perf_counter()
    child = subprocess.Popen([binary, program], stdout=subprocess.PIPE)
    output = child.stdout.read()
    _, status, usage = os.wait4(child.pid, 0)
    child.returncode = status
    if status:
        sys.exit(f"{binary} {program} ended with {status}")
    return (time.perf_counter() - start) * 1000, usage.ru_maxrss / 2**20, output


def counted(binary, program):
    report = subprocess.run(["/usr/bin/time", "-l", binary, program], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True).stderr
    find = lambda name: int(re.search(rf"(\d+)\s+{name}", report)[1])
    return find("cycles elapsed") / 1e6, find("maximum resident set size") / 2**20, ""


def serve(binary, path):
    url = f"http://127.0.0.1:{PORT}{path}"
    server = subprocess.Popen([binary, "benchmarks/http/server.kp"], cwd=ROOT, env=dict(os.environ, PORT=PORT), stdout=subprocess.DEVNULL)
    try:
        for _ in range(100):
            try:
                answer = urllib.request.urlopen(url).read()
                break
            except OSError:
                time.sleep(0.02)
        out = subprocess.run(["wrk", "-t2", "-c32", "-d2s", url], capture_output=True, text=True).stdout
    finally:
        server.send_signal(signal.SIGTERM)
        _, _, usage = os.wait4(server.pid, 0)
        server.returncode = 0
    if "Non-2xx" in out or "Socket errors" in out:
        sys.exit(out)
    done = int(re.search(r"(\d+) requests in", out)[1])
    return 1e6 * (usage.ru_utime + usage.ru_stime) / done, usage.ru_maxrss / 2**20, answer


def footprint(pid):
    info = (ctypes.c_uint64 * 64)()
    ctypes.CDLL(None).proc_pid_rusage(pid, 0, info)
    return info[9] / 2**20


def watch(builds, seconds, every):
    for build in builds:
        server = subprocess.Popen([build, "benchmarks/http/server.kp"], cwd=ROOT, env=dict(os.environ, PORT=PORT), stdout=subprocess.DEVNULL)
        try:
            time.sleep(1)
            rows = [footprint(server.pid)]
            for path in ("/json", "/hello", "/file"):
                load = ["wrk", "-t2", "-c100", f"-d{seconds}s", f"http://127.0.0.1:{PORT}{path}"]
                load = subprocess.Popen(load, stdout=subprocess.PIPE, text=True)
                while load.poll() is None:
                    time.sleep(every)
                    rows.append(footprint(server.pid))
                if "Non-2xx" in load.stdout.read():
                    sys.exit(f"{build} answered wrongly")
            time.sleep(20)
            rows.append(footprint(server.pid))
        finally:
            server.terminate()
            server.wait()
        loaded = rows[1:-1]
        third = len(loaded) // 3
        parts = [f"{statistics.median(loaded[at * third : (at + 1) * third]):.1f}" for at in range(3)]
        print(f"{os.path.basename(build):10} before {rows[0]:.1f}  median under each load {' '.join(parts)}  most {max(rows):.1f}  at rest {rows[-1]:.1f}", flush=True)


def compare(name, runs, builds, once):
    rows = {build: [] for build in builds}
    answers = set()
    for at in range(runs + 1):
        turn = at % len(builds)
        for build in builds[turn:] + builds[:turn]:
            *numbers, answer = once(os.path.abspath(build))
            answers.add(answer)
            if at:
                rows[build].append(numbers)
    if len(answers) != 1:
        sys.exit(f"{name}: answers differ")
    first = [statistics.median(column) for column in zip(*rows[builds[0]])]
    ratios = []
    for build in builds:
        spent, memory = zip(*rows[build])
        ratios.append((first[0] / statistics.median(spent), statistics.median(memory) / first[1]))
        print(f"{name:14} {os.path.basename(build):10} {spread(spent):32} {ratios[-1][0]:5.2f}x   {spread(memory):30} {ratios[-1][1]:5.2f}", flush=True)
    return ratios


def share(binary, program, folder):
    with open(program) as file:
        source = file.read()
    last = list(re.finditer(r"^for .* in range\((\d+)\)", source, re.M))[-1]
    longer = os.path.join(folder, "longer.kp")
    with open(longer, "w") as file:
        file.write(source[: last.start(1)] + str(30 * int(last[1])) + source[last.end(1) :])
    child = subprocess.Popen([binary, longer], stdout=subprocess.DEVNULL)
    time.sleep(0.3)
    text = subprocess.run(["sample", str(child.pid), "2", "1", "-mayDie"], capture_output=True, text=True).stdout
    child.kill()
    child.wait()
    rows = re.findall(r"^\s+(\S.*?)  \(in ([^)]+)\).*?\s(\d+)$", text.split("Sort by top of stack")[1], re.M)
    rows = [(name, where, int(count)) for name, where, count in rows if not re.search(r"semwait|ulock_wait|cvwait|kevent|workq|poll", name)]
    total = sum(count for *_, count in rows)
    inside = sum(count for name, where, count in rows if "malloc" in where or ALLOCATOR.search(name))
    top = ", ".join(f"{name[:40]} {100 * count / total:.0f}%" for name, _, count in rows[:6])
    print(f"{os.path.basename(program):14} {100 * inside / total:5.1f}% of {total}   {top}", flush=True)


def main():
    what = sys.argv[1]
    if what == "share":
        with tempfile.TemporaryDirectory() as folder:
            for program in PROGRAMS:
                share(sys.argv[2], program, folder)
        return
    if what == "watch":
        watch([os.path.abspath(build) for build in sys.argv[2].split(",")], int(sys.argv[3]), float(sys.argv[4]))
        return
    runs, builds, names = int(sys.argv[2]), sys.argv[3].split(","), sys.argv[4:]
    with tempfile.TemporaryDirectory() as folder:
        if what == "serve":
            found = [compare(path, runs, builds, lambda build: serve(build, path)) for path in names]
        else:
            paths = PROGRAMS if what == "programs" else list(suite(folder))
            paths = [path for path in paths if not names or any(name in path for name in names)]
            once = counted if os.environ.get("CYCLES") else run
            found = [compare(os.path.basename(path), runs, builds, lambda build: once(build, path)) for path in paths]
    for build, column in zip(builds, zip(*found)):
        print(f"median of the ratios, {os.path.basename(build):10} time {statistics.median(r[0] for r in column):.3f}x   memory {statistics.median(r[1] for r in column):.3f}")


main()
