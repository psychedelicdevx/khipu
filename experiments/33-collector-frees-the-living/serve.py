import http.client, json, os, secrets, shutil, signal, socketserver, subprocess, sys, threading, time

import count
from count import BINARY, OUT, ROOT, clean, analyzed, pooled, show, title, environment

PORT = 18433
STORE = {}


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


def ask(method, path, body=None, headers={}):
    link = http.client.HTTPConnection("127.0.0.1", PORT, timeout=60)
    link.request(method, path, body, headers)
    reply = link.getresponse()
    text = reply.read().decode()
    link.close()
    if reply.status >= 400:
        sys.exit(f"{method} {path}: {reply.status} {text[:200]}")
    return text


def web():
    for i in range(2000):
        ask("POST", "/notes", f"note number {i}, buy more cotton for the loom")
    for _ in range(5):
        ask("GET", "/notes")


def plain():
    for _ in range(200):
        ask("GET", "/hello")
        ask("GET", "/json?a=1&b=two")


def table():
    for i in range(50):
        ask("GET", f"/{i}")


def backend():
    kind = {"content-type": "application/json"}
    for user in range(5):
        form = json.dumps({"name": f"user-{user}-{time.time()}", "password": "correct horse battery"})
        ask("POST", "/signup", form, kind)
        token = json.loads(ask("POST", "/signin", form, kind))["token"]
        mine = {"authorization": f"Bearer {token}"}
        for note in range(100):
            ask("POST", "/api/notes", f"note {note}: buy more cotton for the loom", mine)
        for _ in range(3):
            ask("GET", "/api/notes", headers=mine)
            ask("GET", "/api/audit", headers=mine)
            ask("GET", "/me", headers=mine)


def served(path, load, **extra):
    clean()
    process = subprocess.Popen([BINARY, path], cwd=ROOT, env=environment(PORT=str(PORT), **extra),
                               stdout=subprocess.DEVNULL, stderr=open(os.path.join(OUT, "errors"), "w"))
    try:
        for _ in range(200):
            try:
                http.client.HTTPConnection("127.0.0.1", PORT, timeout=1).connect()
                break
            except OSError:
                time.sleep(0.1)
        load()
    finally:
        process.send_signal(signal.SIGTERM)
        process.wait(timeout=60)
    rows = analyzed()
    out = pooled(rows)
    out["threads"] = [row["peak"] for row in rows]
    out["largest"] = max(rows, key=lambda row: row["peak"])
    return out


def moved(path):
    source = open(os.path.join(ROOT, path)).read().replace("Http.serve(8080,", f"Http.serve({PORT},")
    to = os.path.join(OUT, "moved.kp")
    open(to, "w").write(source)
    return to


os.makedirs(OUT, mode=0o700, exist_ok=True)
os.chmod(OUT, 0o700)
results = {}
title("servers, all threads, each at its own largest")
for name, path, load in (
    ("web", moved("examples/web/server.kp"), web),
    ("http", "benchmarks/http/server.kp", plain),
    ("table", "experiments/16-snapshot-start/table.kp", table),
):
    results[name] = served(path, load)
    show(name, results[name])

redis = Redises(("127.0.0.1", 16433), Redis)
threading.Thread(target=redis.serve_forever, daemon=True).start()
data = os.path.join(OUT, "postgres")
shutil.rmtree(data, ignore_errors=True)
word = secrets.token_hex(12)
secret = os.path.join(OUT, "word")
if os.path.lexists(secret):
    os.remove(secret)
try:
    with os.fdopen(os.open(secret, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        file.write(word)
    subprocess.run(["initdb", "-D", data, "-A", "scram-sha-256", "--pwfile", secret, "-U", "khipu", "--locale=C", "-E", "UTF8"],
                   check=True, stdout=subprocess.DEVNULL)
finally:
    if os.path.lexists(secret):
        os.remove(secret)
flags = f"-p 15433 -h 127.0.0.1 -k {OUT}"
subprocess.run(["env", "LC_ALL=C", "pg_ctl", "-D", data, "-w", "-o", flags, "-l", os.path.join(OUT, "postgres.log"), "start"], check=True,
               stdout=subprocess.DEVNULL)
try:
    results["backend"] = served(
        "examples/backend/main.kp", backend,
        KHIPU_POSTGRES_URL=f"postgres://khipu:{word}@127.0.0.1:15433/postgres?sslmode=disable",
        KHIPU_REDIS_URL="redis://127.0.0.1:16433",
        AUDIT_DB=os.path.join(OUT, "audit.sqlite"),
    )
    show("backend", results["backend"])
finally:
    subprocess.run(["pg_ctl", "-D", data, "-m", "fast", "stop"], stdout=subprocess.DEVNULL)
    shutil.rmtree(data, ignore_errors=True)
json.dump(results, open(os.path.join(OUT, "servers.json"), "w"))
clean()
