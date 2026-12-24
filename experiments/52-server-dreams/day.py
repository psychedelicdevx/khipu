import contextlib, ctypes, json, os, random, secrets, shutil, signal, socket, socketserver, statistics, subprocess, sys, tempfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PORT, POSTGRES, REDIS = 18552, 15552, 16552
USERS, WORD = 20, "correct horse battery"
STORE = {}
PROGRAMS = {
    "backend": os.path.join(ROOT, "examples/backend/main.kp"),
    "again": os.path.join(ROOT, "examples/backend/main.kp"),
    "quiet": os.path.join(ROOT, "examples/backend/main.kp"),
    "floor": os.path.join(HERE, "floor.kp"),
}
libc = ctypes.CDLL(None)
base = (ctypes.c_uint32 * 2)()
libc.mach_timebase_info(base)


class Redis(socketserver.StreamRequestHandler):
    def handle(self):
        while line := self.rfile.readline():
            words = []
            for _ in range(int(line[1:])):
                size = int(self.rfile.readline()[1:])
                words.append(self.rfile.read(size + 2)[:-2].decode())
            name = words[0].upper()
            if name == "GET":
                held = STORE.get(words[1])
                reply = b"$-1\r\n" if held is None else b"$%d\r\n%s\r\n" % (len(str(held)), str(held).encode())
            elif name == "INCR":
                STORE[words[1]] = STORE.get(words[1], 0) + 1
                reply = b":%d\r\n" % STORE[words[1]]
            elif name.startswith("EVAL"):
                reply = b"*3\r\n:1\r\n:4\r\n:0\r\n"
            else:
                reply = b"+PONG\r\n" if name == "PING" else b"+OK\r\n"
            self.wfile.write(reply)


class Redises(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def day(count, seed, passwords=True):
    draw = random.Random(seed)
    kinds = [("home", 20), ("me", 20), ("notes", 24), ("add", 12), ("audit", 6), ("health", 6), ("missing", 5),
             ("stranger", 3), ("signin", 2), ("signup", 1), ("signout", 1)]
    if not passwords:
        kinds = [(kind, share) for kind, share in kinds if kind not in ("signin", "signup")]
    names, shares = zip(*kinds)
    return [request(kind, draw, turn) for turn, kind in enumerate(draw.choices(names, shares, k=count))]


def request(kind, draw, turn):
    user = draw.randrange(USERS)
    form = {"name": f"user-{user}", "password": WORD}
    if kind == "home":
        return user, "GET", "/", draw.random() < 0.5, ""
    if kind == "add":
        body = f"note {turn}: buy more cotton for the loom"
        if draw.random() < 0.1:
            body = draw.choice(["  ", "x" * 1001])
        return user, "POST", "/api/notes", True, body
    if kind == "stranger":
        return user, "GET", draw.choice(["/me", "/api/notes"]), False, ""
    if kind == "signin":
        chance = draw.random()
        if chance < 0.1:
            return user, "POST", "/signin", False, "[1]"
        if chance < 0.35:
            form["password"] = "a wrong password"
        return user, "POST", "/signin", False, json.dumps(form)
    if kind == "signup":
        if draw.random() < 0.5:
            form["name"] = f"new-{turn}"
        return user, "POST", "/signup", False, json.dumps(form)
    method, path = {"me": ("GET", "/me"), "notes": ("GET", "/api/notes"), "audit": ("GET", "/api/audit"),
                    "health": ("GET", "/health"), "missing": ("GET", f"/nothing/{turn}"), "signout": ("POST", "/signout")}[kind]
    return user, method, path, kind not in ("health", "missing"), ""


def wire(method, path, headers="", body=""):
    kind = "content-type: application/json\r\n" if body[:1] in ("{", "[") else ""
    return f"{method} {path} HTTP/1.1\r\nhost: x\r\n{headers}{kind}content-length: {len(body)}\r\n\r\n{body}".encode()


class Client:
    def __init__(self):
        self.link = socket.create_connection(("127.0.0.1", PORT), timeout=30)
        self.link.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.held = b""

    def ask(self, bytes):
        self.link.sendall(bytes)
        while b"\r\n\r\n" not in self.held:
            self.held += self.more()
        head, _, rest = self.held.partition(b"\r\n\r\n")
        size = next(int(line[15:]) for line in head.lower().split(b"\r\n") if line.startswith(b"content-length:"))
        while len(rest) < size:
            rest += self.more()
        self.held = rest[size:]
        return int(head[9:12]), head.decode(), rest[:size].decode()

    def more(self):
        got = self.link.recv(65536)
        assert got, "the server closed the connection"
        return got


def spent(pid):
    info = (ctypes.c_uint64 * 64)()
    assert libc.proc_pid_rusage(pid, 4, ctypes.byref(info)) == 0
    return (info[2] + info[3]) * base[0] / base[1] / 1e3


def psql(text):
    subprocess.run(["psql", "-q", "-h", "127.0.0.1", "-p", str(POSTGRES), "-U", "khipu", "postgres", "-c", text],
                   check=True, env={**os.environ, "PGPASSWORD": SECRET}, stderr=subprocess.DEVNULL)


def run(binary, program, requests, connections, watch=None):
    psql("drop table if exists notes; drop table if exists users")
    STORE.clear()
    with tempfile.TemporaryDirectory() as folder:
        source = open(PROGRAMS[program]).read()
        if program == "quiet":
            source = source.replace("Log.requests(true)", "Log.requests(false)")
        with open(os.path.join(folder, "server.kp"), "w") as file:
            file.write(source)
        with open(os.path.join(folder, "errors"), "w") as errors:
            server = subprocess.Popen([binary, os.path.join(folder, "server.kp")], stdout=subprocess.DEVNULL, stderr=errors, env={
                **os.environ, "PORT": str(PORT), "AUDIT_DB": os.path.join(folder, "audit.sqlite"),
                "JWT_SECRET": "k" * 40, "SESSION_KEY": "a" * 43 + "=",
                "KHIPU_POSTGRES_URL": f"postgres://khipu:{SECRET}@127.0.0.1:{POSTGRES}/postgres?sslmode=disable",
                "KHIPU_REDIS_URL": f"redis://127.0.0.1:{REDIS}"})
        try:
            for _ in range(200):
                try:
                    first = Client()
                    break
                except ConnectionRefusedError:
                    time.sleep(0.05)
            tokens = []
            for user in range(USERS):
                form = json.dumps({"name": f"user-{user}", "password": WORD})
                assert first.ask(wire("POST", "/signup", "", form))[0] == 201
                status, head, _ = first.ask(wire("POST", "/signin", "", form))
                assert status == 200, head
                cookie = next(line[12:].split(";")[0] for line in head.split("\r\n") if line.lower().startswith("set-cookie:"))
                tokens.append(f"cookie: {cookie}\r\n" if user % 2 == 0 else f"authorization: Bearer {token(user)}\r\n")
            psql("insert into notes (user_id, body) select id, 'note ' || n || ': buy more cotton for the loom' from users, generate_series(1, 10) n")
            turns = [[] for _ in range(connections)]
            for user, method, path, known, body in requests:
                turns[user % connections].append(wire(method, path, tokens[user] if known else "", body))
            clients = [Client() for _ in turns]
            answers = [[] for _ in turns]
            threads = [threading.Thread(target=lambda n=n: answers[n].extend(clients[n].ask(one) for one in turns[n])) for n in range(connections)]
            finish = watch(server.pid) if watch else None
            before = spent(server.pid)
            for thread in threads:
                thread.start()
            for thread in threads:
                thread.join()
            used = (spent(server.pid) - before) / len(requests)
            if finish:
                finish()
            assert sum(map(len, answers)) == len(requests), open(os.path.join(folder, "errors")).read()[:2000]
            return used, [[answer[0] for answer in each] for each in answers], open(os.path.join(folder, "errors")).read()
        finally:
            server.send_signal(signal.SIGTERM)
            server.wait(timeout=60)


def token(user):
    import base64, hashlib, hmac
    pack = lambda data: base64.urlsafe_b64encode(data).rstrip(b"=")
    body = pack(b'{"alg":"HS256","typ":"JWT"}') + b"." + pack(json.dumps({"sub": f"user-{user}", "uid": user + 1, "exp": int(time.time()) + 28800}).encode())
    return (body + b"." + pack(hmac.new(b"k" * 40, body, hashlib.sha256).digest())).decode()


def show(values):
    return f"{statistics.median(values):8.1f} ({min(values):.1f}-{max(values):.1f})"


def compare(binary, name, requests, connections, rounds, programs):
    taken, statuses = {program: [] for program in programs}, {}
    for turn in range(rounds):
        for program in programs if turn % 2 == 0 else programs[::-1]:
            used, got, errors = run(binary, program, requests, connections)
            taken[program].append(used)
            assert statuses.setdefault("all", got) == got, f"{program} gave other statuses"
            assert "error" not in errors.lower() or name.startswith("day"), errors[:2000]
    middle = statistics.median(taken["backend"])
    for program in programs:
        print(f"{name:22} {connections:3} {program:8} {show(taken[program])} us  {middle / statistics.median(taken[program]):.3f}x", flush=True)


SECRET = secrets.token_hex(12)


@contextlib.contextmanager
def services():
    redis = Redises(("127.0.0.1", REDIS), Redis)
    threading.Thread(target=redis.serve_forever, daemon=True).start()
    folder = tempfile.mkdtemp()
    data = os.path.join(folder, "postgres")
    word = os.path.join(folder, "word")
    with os.fdopen(os.open(word, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        file.write(SECRET)
    subprocess.run(["initdb", "-D", data, "-A", "scram-sha-256", "--pwfile", word, "-U", "khipu", "--locale=C", "-E", "UTF8"],
                   check=True, stdout=subprocess.DEVNULL)
    os.remove(word)
    subprocess.run(["pg_ctl", "-D", data, "-w", "-o", f"-p {POSTGRES} -h 127.0.0.1 -k {folder}", "-l", os.path.join(folder, "log"), "start"],
                   check=True, stdout=subprocess.DEVNULL, env={**os.environ, "LC_ALL": "C"})
    try:
        yield
    finally:
        subprocess.run(["pg_ctl", "-D", data, "-m", "fast", "-w", "stop"], stdout=subprocess.DEVNULL)
        shutil.rmtree(folder)
        redis.shutdown()


if __name__ == "__main__":
    binary, what, rounds, count = os.path.abspath(sys.argv[1]), sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    with services():
        if what == "day":
            for passwords, name in ((True, "day"), (False, "day without passwords")):
                for connections in (1, 16):
                    compare(binary, name, day(count, 1, passwords), connections, rounds, ["backend", "again", "floor"])
        elif what == "log":
            for connections in (1, 16):
                compare(binary, "day without passwords", day(count, 1, False), connections, rounds, ["backend", "quiet"])
                draw = random.Random(2)
                compare(binary, "notes", [request("notes", draw, turn) for turn in range(count)], connections, rounds, ["backend", "quiet"])
        else:
            for kind in ("home", "me", "notes", "add", "audit", "health", "missing", "stranger", "signin"):
                draw = random.Random(2)
                compare(binary, kind, [request(kind, draw, turn) for turn in range(100 if kind == "signin" else count)], 1, rounds, ["backend", "floor"])
