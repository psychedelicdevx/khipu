import collections, ctypes, http.client, multiprocessing, os, shutil, subprocess, sys, tempfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
PORT = int(os.environ.get("PORT", "18547"))
SECONDS = float(os.environ.get("SECONDS_EACH", "4"))
CLIENTS = 8
SWAP = 2


def swap(folder, how):
    libc = ctypes.CDLL(None)
    links = [os.path.join(folder, "../outside"), "inside"]
    door, other = folder + "/door", folder + "/other"
    while True:
        if how == "a link moves":
            for to in links:
                os.symlink(to, other)
                os.rename(other, door)
        else:
            libc.renamex_np(door.encode(), other.encode(), SWAP)


def ask(route, until, seen, lock):
    connection = http.client.HTTPConnection("127.0.0.1", PORT, timeout=10)
    mine = collections.Counter()
    while time.time() < until:
        connection.request("GET", route)
        reply = connection.getresponse()
        body = reply.read().decode()
        mine["outside" if body.startswith("outside") else "inside" if body.startswith("inside") else str(reply.status)] += 1
    with lock:
        seen.update(mine)


def run(binary, route, how):
    root = os.path.realpath(tempfile.mkdtemp())
    folder = root + "/given"
    for name in ("outside", "given/inside"):
        os.makedirs(f"{root}/{name}")
        for file in ("name.txt", "log.txt"):
            with open(f"{root}/{name}/{file}", "w") as to:
                to.write("" if file == "log.txt" else name.removeprefix("given/") + "\n")
    if how == "a link moves":
        os.symlink("inside", folder + "/door")
    else:
        shutil.copytree(folder + "/inside", folder + "/door")
        os.symlink(root + "/outside", folder + "/other")
    time.sleep(3.2)
    env = {**os.environ, "FOLDER": folder, "PORT": str(PORT)}
    words = [binary, "--allow", f"file={folder},env,serve", HERE + "/swapped.kp"]
    server = subprocess.Popen(words, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    swapper = multiprocessing.get_context("fork").Process(target=swap, args=(folder, how))
    seen, lock = collections.Counter(), threading.Lock()
    try:
        time.sleep(0.4)
        swapper.start()
        until = time.time() + SECONDS
        asking = [threading.Thread(target=ask, args=(route, until, seen, lock)) for _ in range(CLIENTS)]
        [one.start() for one in asking]
        [one.join() for one in asking]
    finally:
        swapper.kill()
        swapper.join()
        server.terminate()
        server.wait()
        written = os.path.getsize(root + "/outside/log.txt")
        shutil.rmtree(root)
    return seen, written


for how in ("a link moves", "a folder and a link change places"):
    for route in ("/served", "/read", "/append"):
        for binary in sys.argv[1:]:
            seen, written = run(os.path.abspath(binary), route, how)
            total = sum(seen.values())
            out = written if route == "/append" else seen["outside"]
            print(f"{how:34} {route:8} {os.path.basename(binary):12} {total:6} requests, {out:5} reached outside, {dict(seen)}", flush=True)
