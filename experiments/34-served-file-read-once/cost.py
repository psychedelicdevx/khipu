import os, re, statistics, subprocess, sys, tempfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PORT = os.environ.get("PORT", "18535")
SECONDS = os.environ.get("SECONDS_EACH", "1")
FOLDER = tempfile.mkdtemp()
SMALL, LARGE, HUGE, BUSY = "small.txt", "large.bin", "huge.bin", "busy.txt"
EACH = os.path.join(FOLDER, "each.lua")


def write(name, contents):
    with open(os.path.join(FOLDER, name), "wb") as file:
        file.write(contents)


def prepare():
    write(SMALL, b"served file\n")
    write(LARGE, os.urandom(64 * 1024 + 1))
    write(HUGE, os.urandom(1024 * 1024))
    write(BUSY, b"served file\n")
    for n in range(2000):
        write(f"n{n}", os.urandom(60_000))
    write("each.lua", b'local n = 0\nrequest = function()\n  n = (n + 7) % 2000\n  return wrk.format("GET", "/n" .. n)\nend\n')
    time.sleep(3.5)


def keep_busy(stop):
    n = 0
    with open(os.path.join(FOLDER, BUSY), "r+b", buffering=0) as file:
        while not stop.wait(0.02):
            n += 1
            os.pwrite(file.fileno(), b"served %04d" % (n % 10_000), 0)


def turn(binary, route, load, extra):
    ours = route[1:] in (SMALL, LARGE, HUGE, BUSY, "each")
    program = HERE + "/files.kp" if ours else "benchmarks/http/server.kp"
    words = [binary, *extra, program]
    server = subprocess.Popen(words, cwd=ROOT, env={**os.environ, "PORT": PORT, "FOLDER": FOLDER}, stdout=subprocess.DEVNULL)
    stop = threading.Event()
    writer = threading.Thread(target=keep_busy, args=(stop,))
    if route[1:] == BUSY:
        writer.start()
    try:
        time.sleep(0.4)
        threads, connections = load.split(",")
        script = ["-s", EACH] if route == "/each" else []
        out = subprocess.run(["wrk", f"-t{threads}", f"-c{connections}", f"-d{SECONDS}s", *script, f"http://127.0.0.1:{PORT}{route}"], capture_output=True, text=True).stdout
    finally:
        stop.set()
        server.terminate()
        _, _, used = os.wait4(server.pid, 0)
        server.returncode = 0
    assert "Non-2xx" not in out and "Socket errors" not in out, out
    done = int(re.search(r"(\d+) requests in", out)[1])
    return {
        "cpu us": 1e6 * (used.ru_utime + used.ru_stime) / done,
        "k req/s": float(re.search(r"Requests/sec:\s*([\d.]+)", out)[1]) / 1e3,
        "peak MB": used.ru_maxrss / 1e6,
    }


rounds, loads, routes, binaries = int(sys.argv[1]), sys.argv[2].split(), sys.argv[3].split(), sys.argv[4:]
extra = os.environ.get("WITH", "").split()
prepare()
for load in loads:
    for route in routes:
        taken = {binary: [] for binary in binaries}
        for at in range(rounds):
            for binary in binaries[at % len(binaries):] + binaries[:at % len(binaries)]:
                taken[binary].append(turn(os.path.abspath(binary), route, load, extra))
        for what in taken[binaries[0]][0]:
            base = statistics.median(run[what] for run in taken[binaries[0]])
            for binary in binaries:
                values = [run[what] for run in taken[binary]]
                middle = statistics.median(values)
                print(f"{load:6} {route:10} {what:8} {os.path.basename(binary):12} {middle:8.2f}  {min(values):.2f}-{max(values):.2f}  {base / middle:.3f}x", flush=True)
subprocess.run(["rm", "-r", FOLDER])
