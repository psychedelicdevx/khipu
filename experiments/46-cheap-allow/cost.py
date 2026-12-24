import os, re, shutil, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PORT = os.environ.get("PORT", "18546")
SECONDS = os.environ.get("SECONDS_EACH", "1")
FOLDER = os.path.realpath(tempfile.mkdtemp())
SERVER = "benchmarks/http/server.kp"
FILES = HERE + "/files.kp"
ROUTES = {
    "file": ("/file", SERVER, "benchmarks"),
    "hello": ("/hello", SERVER, "benchmarks"),
    "near": ("/near.txt", FILES, FOLDER),
    "deep": ("/1/2/3/4/5/6/7/8/9/10/deep.txt", FILES, FOLDER),
    "link": ("/link/near.txt", FILES, FOLDER),
    "read": ("/read/near.txt", FILES, FOLDER),
    "read-rel": ("/read/served.txt", FILES, "benchmarks/http"),
    "read-deep": ("/read/1/2/3/4/5/6/7/8/9/10/deep.txt", FILES, FOLDER),
    "read-link": ("/read/link/near.txt", FILES, FOLDER),
    "large": ("/large.bin", FILES, FOLDER),
    "missing": ("/missing.txt", FILES, FOLDER),
}


def prepare():
    os.makedirs(FOLDER + "/1/2/3/4/5/6/7/8/9/10")
    os.makedirs(FOLDER + "/real")
    os.symlink("real", FOLDER + "/link")
    for name in ("near.txt", "real/near.txt", "1/2/3/4/5/6/7/8/9/10/deep.txt"):
        with open(f"{FOLDER}/{name}", "w") as file:
            file.write("served file\n")
    with open(FOLDER + "/large.bin", "wb") as file:
        file.write(os.urandom(64 * 1024 + 1))
    time.sleep(3.5)


def turn(binary, listed, route, load):
    path, program, folder = ROUTES[route]
    words = [binary, *(["--allow", f"file={folder},env,serve"] if listed else []), program]
    env = {**os.environ, "PORT": PORT, "FOLDER": folder}
    server = subprocess.Popen(words, cwd=ROOT, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(0.4)
        threads, connections = load.split(",")
        out = subprocess.run(["wrk", f"-t{threads}", f"-c{connections}", f"-d{SECONDS}s", f"http://127.0.0.1:{PORT}{path}"], capture_output=True, text=True).stdout
    finally:
        server.terminate()
        _, _, used = os.wait4(server.pid, 0)
        server.returncode = 0
    assert route == "missing" or "Non-2xx" not in out, out
    assert "Socket errors" not in out, out
    return 1e6 * (used.ru_utime + used.ru_stime) / int(re.search(r"(\d+) requests in", out)[1])


rounds, loads, routes, binaries = int(sys.argv[1]), sys.argv[2].split(), sys.argv[3].split(), sys.argv[4:]
variants = [(binary, listed) for binary in binaries for listed in (False, True)]
prepare()
try:
    for route in routes:
        for load in loads:
            taken = {variant: [] for variant in variants}
            for at in range(rounds):
                for variant in variants[at % len(variants):] + variants[:at % len(variants)]:
                    taken[variant].append(turn(os.path.abspath(variant[0]), variant[1], route, load))
            for (binary, listed), values in taken.items():
                without = statistics.median(taken[binary, False])
                middle = statistics.median(values)
                name = os.path.basename(binary) + (" with a list" if listed else "")
                print(f"{route:9} {load:5} {name:32} {middle:7.2f} us  {min(values):.2f}-{max(values):.2f}  {middle / without:.3f} of without", flush=True)
finally:
    shutil.rmtree(FOLDER)
