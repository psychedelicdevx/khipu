import ctypes, os, re, statistics, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PORT = os.environ.get("PORT", "18527")
THREADS, CONNECTIONS = os.environ.get("LOAD", "2,32").split(",")
SECONDS = os.environ.get("SECONDS_EACH", "2")
libc = ctypes.CDLL(None)


def counters(pid):
    info = (ctypes.c_uint64 * 64)()
    assert libc.proc_pid_rusage(pid, 4, ctypes.byref(info)) == 0
    return info[31], info[32]


def turn(binary, route):
    server = subprocess.Popen([binary, "benchmarks/http/server.kp"], cwd=ROOT, env={**os.environ, "PORT": PORT}, stdout=subprocess.DEVNULL)
    try:
        time.sleep(0.4)
        before = counters(server.pid)
        out = subprocess.run(["wrk", f"-t{THREADS}", f"-c{CONNECTIONS}", f"-d{SECONDS}s", f"http://127.0.0.1:{PORT}{route}"], capture_output=True, text=True).stdout
        after = counters(server.pid)
    finally:
        server.terminate()
        _, _, used = os.wait4(server.pid, 0)
        server.returncode = 0
    assert "Non-2xx" not in out and "Socket errors" not in out, out
    done = int(re.search(r"(\d+) requests in", out)[1])
    rate = float(re.search(r"Requests/sec:\s*([\d.]+)", out)[1])
    return {
        "cpu us": 1e6 * (used.ru_utime + used.ru_stime) / done,
        "user us": 1e6 * used.ru_utime / done,
        "k instr": (after[0] - before[0]) / done / 1e3,
        "k cycles": (after[1] - before[1]) / done / 1e3,
        "k req/s": rate / 1e3,
    }


rounds, routes, binaries = int(sys.argv[1]), sys.argv[2].split(","), sys.argv[3:]
for route in routes:
    taken = {binary: [] for binary in binaries}
    for _ in range(rounds):
        for binary in binaries:
            taken[binary].append(turn(os.path.abspath(binary), route))
    for what in taken[binaries[0]][0]:
        base = statistics.median(run[what] for run in taken[binaries[0]])
        for binary in binaries:
            values = [run[what] for run in taken[binary]]
            middle = statistics.median(values)
            print(f"{route:7} {what:9} {os.path.basename(binary):14} {middle:8.2f}  {min(values):.2f}-{max(values):.2f}  {base / middle:.3f}x")
