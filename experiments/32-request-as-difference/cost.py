import collections, ctypes, os, re, statistics, subprocess, sys, tempfile

from mixes import HERE, MIXES, PORT, Server, requests

libc = ctypes.CDLL(None)
what, binary, rounds = sys.argv[1], os.path.abspath(sys.argv[2]), int(sys.argv[3])
wanted = sys.argv[4:] or list(MIXES)
SECONDS = os.environ.get("SECONDS_EACH", "1")
THREADS, CONNECTIONS = os.environ.get("LOAD", "2,32").split(",")
base = (ctypes.c_uint32 * 2)()
libc.mach_timebase_info(base)


def spent(pid):
    info = (ctypes.c_uint64 * 64)()
    assert libc.proc_pid_rusage(pid, 4, ctypes.byref(info)) == 0
    return (info[2] + info[3]) * base[0] / base[1] / 1e3


def load(mix, threads, connections):
    with tempfile.NamedTemporaryFile("w", suffix=".txt") as turns:
        turns.write("".join(f"{method} {path} {body or ''}\n" for method, path, body in requests(mix, 400)))
        turns.flush()
        out = subprocess.run(["wrk", f"-t{threads}", f"-c{connections}", f"-d{SECONDS}s", "-s", f"{HERE}/time.lua", f"http://127.0.0.1:{PORT}", "--", turns.name], capture_output=True, text=True).stdout
    assert "Socket errors" not in out and "requests in" in out, out
    return int(re.search(r"(\d+) requests in", out)[1])


def drive(server, mix, threads, connections):
    server.client.close()
    before = spent(server.process.pid)
    if mix == "web-write":
        server.send(requests(mix, 400))
        done = 400
    else:
        done = load(mix, threads, connections)
    return (spent(server.process.pid) - before) / done


def show(values):
    return f"{statistics.median(values):8.2f} ({min(values):.2f}-{max(values):.2f})"


def ceiling():
    ways = {"as it is": {}, "answer kept": {"KHIPU_TRACE": "keep"}}
    for mix in wanted:
        if mix == "web-write":
            continue
        taken = {way: [] for way in ways}
        for _ in range(rounds):
            for way, env in ways.items():
                with Server(binary, mix, **env) as server:
                    taken[way].append(drive(server, mix, THREADS, CONNECTIONS))
        first, second = taken.values()
        print(f"{mix:14} {THREADS},{CONNECTIONS} {show(first)} {show(second)} us  {statistics.median(first) / statistics.median(second):.3f}x", flush=True)


def handler():
    for mix in wanted:
        for way in ("time", "time-bytecode"):
            whole, inside, cpu = [], [], []
            natives = collections.defaultdict(list)
            for _ in range(rounds):
                with tempfile.NamedTemporaryFile() as out:
                    with Server(binary, mix, KHIPU_TRACE=way, KHIPU_TRACE_OUT=out.name, KHIPU_WORKERS="1") as server:
                        cpu.append(drive(server, mix, 1, 1))
                    rows = [line.split("\t") for line in open(out.name).read().splitlines()]
                rows = rows[0 if mix == "web-write" else len(rows) // 5 :]
                built_in = [{name: int(rest.split("/")[0]) for name, rest in (cell.split("=") for cell in row[2:])} for row in rows]
                cut = statistics.quantiles([int(row[1]) for row in rows], n=100)[97]
                kept = [(int(row[1]), used) for row, used in zip(rows, built_in) if int(row[1]) <= cut]
                whole.append(statistics.fmean(t for t, _ in kept) / 1e3)
                inside.append(statistics.fmean(sum(used.values()) for _, used in kept) / 1e3)
                for name in {name for _, used in kept for name in used}:
                    natives[name].append(statistics.fmean(used.get(name, 0) for _, used in kept) / 1e3)
            print(f"{mix:14} {way:13} cpu {show(cpu)} handler {show(whole)} built-ins {show(inside)} us  " + " ".join(f"{name}={statistics.median(v):.2f}" for name, v in sorted(natives.items())), flush=True)


{"ceiling": ceiling, "handler": handler}[what]()
