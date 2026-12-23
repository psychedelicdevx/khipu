import http.client, os, re, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
PORT = int(os.environ.get("PORT", "18532"))
BENCH, WEB = "benchmarks/http/server.kp", "examples/web/server.kp"
ROUTER, REPORT = (f"experiments/32-request-as-difference/{name}.kp" for name in ("router", "report"))


def get(path):
    return lambda n: ("GET", path.replace("N", str(n)), None)


MIXES = {
    "hello": (BENCH, [get("/hello")]),
    "json-same": (BENCH, [get("/json?page=1")]),
    "json-params": (BENCH, [get("/json?page=N")]),
    "file": (BENCH, [get("/file")]),
    "routes": (BENCH, [get("/hello"), get("/json?page=N"), get("/file"), get("/missing")]),
    "web-read": (WEB, [get("/"), get("/notes")]),
    "web-write": (WEB, [lambda n: ("POST", "/notes", f"note {n} of today"), get("/notes")]),
    "router-params": (ROUTER, [get("/notes/N")]),
    "report-same": (REPORT, [get("/report?least=50")]),
    "report-params": (REPORT, [get("/report?least=N")]),
}


def requests(mix, count):
    turns = MIXES[mix][1]
    return [turns[n % len(turns)]((n // len(turns) * 37) % 100) for n in range(count)]


class Server:
    def __init__(self, binary, mix, **env):
        source = open(os.path.join(ROOT, MIXES[mix][0])).read()
        source = source.replace("Http.serve(8080,", f"Http.serve({PORT},")
        source = source.replace('"benchmarks/http/served.txt"', f'"{ROOT}/benchmarks/http/served.txt"')
        self.folder = tempfile.TemporaryDirectory()
        program = os.path.join(self.folder.name, "server.kp")
        open(program, "w").write(source)
        self.process = subprocess.Popen([binary, program], cwd=self.folder.name, env={**os.environ, **env, "PORT": str(PORT)}, stdout=subprocess.DEVNULL)
        for _ in range(100):
            try:
                self.client = http.client.HTTPConnection("127.0.0.1", PORT)
                self.client.connect()
                break
            except ConnectionRefusedError:
                time.sleep(0.05)
        if mix == "web-read":
            self.send([("POST", "/notes", f"note {n} of yesterday") for n in range(10)])

    def send(self, wanted):
        answers = []
        for method, path, body in wanted:
            self.client.request(method, path, body)
            answer = self.client.getresponse()
            answers.append((answer.status, answer.read()))
        return answers

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.client.close()
        self.process.terminate()
        _, _, self.used = os.wait4(self.process.pid, 0)
        self.process.returncode = 0
        self.folder.cleanup()
