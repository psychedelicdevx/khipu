import ctypes, json, os, random, re, select, signal, socket, subprocess, sys, tempfile, threading, time
from multiprocessing import Pipe, Process

PORT = 18553
PLAIN = """fn handle(request: Request) -> Response {
    if request.path == "/said" {
        Log.info("handled", { path: request.path })
    }
    if request.path == "/exit" {
        spawn(fn() { Process.exit(0) })
    }
    if request.path == "/error" {
        spawn(fn() { let missing = [1][3] })
    }
    return Response.text("hello")
}
Log.requests(true)
Http.serve(%d, handle)
""" % PORT
NEW = re.compile(rb'"time":"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z"')
TOOK = re.compile(rb'"ms":[0-9.e-]+\}$')


class Server:
    def __init__(self, binary, errors=None):
        self.folder = tempfile.TemporaryDirectory()
        path = os.path.join(self.folder.name, "server.kp")
        with open(path, "w") as file:
            file.write(PLAIN)
        self.log = os.path.join(self.folder.name, "log")
        with open(self.log, "w") as log:
            self.child = subprocess.Popen([os.path.abspath(binary), path], stdout=subprocess.DEVNULL, stderr=errors or log)
        for _ in range(500):
            try:
                return connect().close()
            except ConnectionRefusedError:
                time.sleep(0.02)
        sys.exit("the server never listened")

    def stop(self):
        self.child.send_signal(signal.SIGTERM)
        self.child.wait(timeout=30)

    def lines(self):
        with open(self.log, "rb") as log:
            text = log.read()
        assert not text or text.endswith(b"\n"), text[-300:]
        return text.split(b"\n")[:-1]


def connect():
    link = socket.create_connection(("127.0.0.1", PORT), timeout=20)
    link.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    return link


def answer(link):
    held = b""
    while b"\r\n\r\n" not in held:
        got = link.recv(65536)
        if not got:
            return held
        held += got
    head, _, body = held.partition(b"\r\n\r\n")
    size = int(re.search(rb"content-length: (\d+)", head.lower()).group(1))
    while len(body) < size:
        body += link.recv(65536)
    return head


def strange(draw):
    control = [*range(1, 9), *range(14, 32)] + (list(range(9, 14)) if draw.random() < 0.05 else [])
    kinds = [lambda: bytes([draw.choice(control)]), lambda: draw.choice([b'"', b"\\", b"/", b"\x7f", b"%00", b"?", b"\x00"]),
             lambda: chr(draw.choice([draw.randrange(128, 0xD800), draw.randrange(0xE000, 0x110000)])).encode(),
             lambda: bytes([draw.randrange(97, 123)])]
    size = draw.choice([1, 5, 20, 20, 80]) if draw.random() < 0.98 else draw.randrange(1000, 9000)
    text = b"".join(draw.choice(kinds)() for _ in range(size))
    if size > 80:
        text = text.replace(b"?", b"")
    if draw.random() < 0.05:
        at = draw.randrange(len(text))
        text = text[:at] + bytes([draw.randrange(128, 256)]) + text[at:]
    return text


def same(old, new, count):
    draw = random.Random(53)
    requests = []
    for turn in range(count):
        method = strange(draw)[:30] if draw.random() < 0.1 else draw.choice([b"GET", b"POST", b"DELETE"])
        requests.append(method + b" /" + strange(draw) + b" HTTP/1.1\r\nx-request-id: r-%d\r\n\r\n" % turn)
    seen = []
    for binary in (old, new):
        server = Server(binary)
        link, statuses = connect(), []
        for request in requests:
            link.sendall(request)
            head = answer(link)
            statuses.append(head[9:12])
            if head[9:12] != b"200":
                link.close()
                link = connect()
        link.close()
        server.stop()
        lines = server.lines()
        for line in lines:
            json.loads(line)
        lines = [TOOK.sub(b"", NEW.sub(b"", line, count=1)) for line in lines]
        seen.append((statuses, lines))
        print(f"{binary}: {len(lines)} lines, {statuses.count(b'400')} requests refused with 400, longest line {max(map(len, lines))} bytes")
    print("the same" if seen[0] == seen[1] else "DIFFERENT")
    assert seen[0] == seen[1] and len(seen[0][1]) >= count * 0.8


def ask(first, connections, count, path, pipe):
    links = [connect() for _ in range(connections)]
    pipe.send("ready")
    pipe.recv()
    done, open_ = [0] * connections, set(range(connections))
    while open_ and min(done[n] for n in open_) < count:
        for n in open_:
            try:
                links[n].sendall(b"GET %s HTTP/1.1\r\nhost: x\r\nx-request-id: c%d-%d\r\n\r\n" % (path, first + n, done[n]))
            except OSError:
                pass
        for n in list(open_):
            try:
                head = answer(links[n])
            except OSError:
                head = b""
            if head[9:12] != b"200":
                open_.discard(n)
                continue
            done[n] += 1
            if b"connection: close" in head.lower():
                open_.discard(n)
    pipe.send(done)


def crowd(count, path, after):
    pipes, workers = [], []
    for first in range(0, 32, 4):
        mine, theirs = Pipe()
        workers.append(Process(target=ask, args=(first, 4, count, path, theirs)))
        workers[-1].start()
        pipes.append(mine)
    for pipe in pipes:
        pipe.recv()
    for pipe in pipes:
        pipe.send("go")
    after()
    answered = [n for pipe in pipes for n in pipe.recv()]
    for worker in workers:
        worker.join()
    return answered


def judge(lines, answered, said):
    kinds = ["handled", "served a request"] if said else ["served a request"]
    got = {}
    for line in lines:
        line = json.loads(line)
        who, turn = line["request"][1:].split("-")
        got.setdefault(int(who), []).append((int(turn), line["message"]))
    for who, count in enumerate(answered):
        assert got.get(who, []) == [(turn, kind) for turn in range(count) for kind in kinds], (who, count, got.get(who, [])[-3:])


def lost(binary, count, stops):
    for path, said in ((b"/", False), (b"/said", True)):
        server = Server(binary)
        answered = crowd(count // 32, path, lambda: None)
        server.stop()
        judge(server.lines(), answered, said)
        print(f"{path.decode()}: {sum(answered)} requests over 32 connections, every line there once, whole and in order", flush=True)
    total = 0
    for turn in range(stops):
        path = (b"/", b"/said")[turn % 2]
        server = Server(binary)
        answered = crowd(10**9, path, lambda: (time.sleep(random.Random(turn).uniform(0.05, 0.6)), server.stop()))
        judge(server.lines(), answered, turn % 2 == 1)
        total += sum(answered)
    print(f"{stops} stops with SIGTERM on the way: {total} answers, every line there once, whole and in order", flush=True)
    read, write = os.pipe()
    server, held = Server(binary, errors=write), []
    os.close(write)

    def slowly():
        while part := os.read(read, 700):
            held.append(part)
            time.sleep(0.0001)

    reader = threading.Thread(target=slowly)
    reader.start()
    answered = crowd(count // 320, b"/", lambda: None)
    server.stop()
    reader.join()
    judge(b"".join(held).split(b"\n")[:-1], answered, False)
    print(f"a pipe read slowly: {sum(answered)} requests, every line there once, whole and in order", flush=True)


def ends(binary, turns):
    for how in ("SIGTERM", "SIGINT", "exit", "error", "SIGABRT", "SIGKILL"):
        lost, total = [], 0
        for turn in range(turns):
            server = Server(binary)

            def end():
                time.sleep(random.Random(turn).uniform(0.05, 0.3))
                if how in ("exit", "error"):
                    link = connect()
                    link.sendall(b"GET /%s HTTP/1.1\r\nx-request-id: end\r\n\r\n" % how.encode())
                else:
                    server.child.send_signal(getattr(signal, how))
                server.child.wait(timeout=30)

            answered = crowd(10**9, b"/", end)
            seen = {}
            for line in server.lines():
                if not line.startswith(b"{"):
                    continue
                who, _, turned = json.loads(line)["request"][1:].partition("-")
                if turned:
                    seen.setdefault(int(who), []).append(int(turned))
            for turns_seen in seen.values():
                assert turns_seen == list(range(len(turns_seen))), "a line is lost in the middle"
            lost.append(sum(max(0, count - len(seen.get(who, []))) for who, count in enumerate(answered)))
            total += sum(answered)
        print(f"{how:8} {turns} times, {total} answers: lines lost each time, median {sorted(lost)[turns // 2]}, most {max(lost)}", flush=True)


def rate(link, count, path=b"/"):
    for turn in range(count):
        link.sendall(b"GET %s HTTP/1.1\r\nx-request-id: c0-%d\r\n\r\n" % (path, turn))
        answer(link)


def wakes(pid):
    info = (ctypes.c_uint64 * 64)()
    assert ctypes.CDLL(None).proc_pid_rusage(pid, 4, info) == 0
    return info[4] + info[5], (info[2] + info[3]) / 1e3


def size(pid):
    return int(subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout) / 1024


def rest(binary):
    server = Server(binary)
    rate(connect(), 2000)
    time.sleep(1)
    before = wakes(server.child.pid)
    time.sleep(5)
    woken, spent = (now - then for now, then in zip(wakes(server.child.pid), before))
    print(f"idle after 2,000 requests, for 5 s: {woken} wake-ups, {spent:.0f} thousand ticks of processor time", flush=True)
    server.stop()

    mine, theirs = os.openpty()
    server = Server(binary, errors=theirs)
    late, link = 0, connect()
    for turn in range(500):
        rate(link, 1)
        if not select.select([mine], [], [], 0.0005)[0]:
            late += 1
            select.select([mine], [], [], 0.1)
        while select.select([mine], [], [], 0)[0]:
            os.read(mine, 4096)
    server.stop()
    print(f"a terminal: {late} of 500 lines came later than 0.5 ms after the answer", flush=True)

    read, write = os.pipe()
    server = Server(binary, errors=write)
    os.close(write)
    os.close(read)
    rate(connect(), 2000)
    before = size(server.child.pid)
    crowd(3000, b"/", lambda: None)
    print(f"a closed pipe: 96,000 more requests, {before:.1f} -> {size(server.child.pid):.1f} MB", flush=True)
    server.stop()

    read, write = os.pipe()
    server = Server(binary, errors=write)
    os.close(write)
    rate(connect(), 100)
    before, stuck = size(server.child.pid), 0
    links = []
    for _ in range(64):
        links.append(connect())
        links[-1].settimeout(0.1)
        try:
            rate(links[-1], 100, b"/" + b"x" * 1000)
        except TimeoutError:
            stuck += 1
    print(f"a full pipe that nobody reads: {stuck} of 64 connections wait, {before:.1f} -> {size(server.child.pid):.1f} MB", flush=True)
    server.child.kill()
    server.child.wait()


if __name__ == "__main__":
    if sys.argv[1] == "same":
        same(sys.argv[2], sys.argv[3], int(sys.argv[4]))
    elif sys.argv[1] == "rest":
        rest(sys.argv[2])
    elif sys.argv[1] == "ends":
        ends(sys.argv[2], int(sys.argv[3]))
    else:
        lost(sys.argv[2], int(sys.argv[3]), int(sys.argv[4]))
