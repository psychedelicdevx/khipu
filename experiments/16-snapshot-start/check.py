import pathlib, subprocess, sys, tempfile, time, urllib.error, urllib.request

khipu = sys.argv[1]
root = pathlib.Path(__file__).resolve().parents[2]
CASES = {
    "shared": """
let shared = [1, 2]
let a = { items: shared, name: "a" }
let b = { items: shared, name: "b" }
print("start")
a.items.push(3)
print(b.items, shared)
""",
    "cycle": """
let ring: list<any> = [1]
ring.push(ring)
let node = { next: none, value: 0 / 0 }
print(ring)
let inner = ring[1]
inner.push(-0.0)
print(ring, ring.len(), node)
""",
    "closures": """
fn counter() {
    let count = 0
    return { up: fn() { count = count + 1
        return count }, now: fn() { return count } }
}
let c = counter()
c.up()
c.up()
print(c.now())
c.up()
print(c.now())
""",
    "deep": """
fn walk(n: number, seen: list<number>) -> number {
    seen.push(n)
    if n == 0 {
        print("bottom", seen)
        return 0
    }
    return n + walk(n - 1, seen)
}
let total = 0
for i in range(3) {
    for x in [4, 5] {
        total = total + walk(x + i, [])
    }
}
print(total)
""",
    "types": """
enum Shape {
    Dot,
    Circle(number),
}
struct Box {
    shape: Shape,
    fn grow(self) {
        self.shape = Shape.Circle(9)
    }
}
let box = Box { shape: Shape.Dot }
let same = box
print(box)
same.grow()
print(box, box.shape == Shape.Circle(9), [true, false], range(3), "é".len())
""",
    "late error": """
fn half(xs: list<number>, at: number) -> number {
    return xs[at] / 2
}
let xs = [1, 2]
print("fine")
print(half(xs, 5))
""",
    "early error": """
fn half(xs: list<number>, at: number) -> number {
    return xs[at] / 2
}
let xs = [1, 2]
let lost = half(xs, 5)
print("never")
""",
    "assert": "let x = 1\nassert(x == 2, \"x is ${x}\")\nprint(x)\n",
    "tasks": """
let table = range(100).map(fn(x) { return x * x })
let results = channel()
fn work(at: number) {
    send(results, table[at])
}
for i in range(20) { spawn(work, i) }
let sum = 0
for i in range(20) { sum = sum + receive(results) }
print(sum)
""",
    "arguments": "let words = [1, 2, 3]\nprint(words, Process.args(), Process.env(\"KHIPU_CHECK\"))\n",
    "nothing": "let x = [1, 2, 3].map(fn(n) { return n + 1 })\n",
    "loop": """
let out = 0
let n = 0
while n < 200000 {
    out = out + n % 7
    if n == 150000 { print("middle", out) }
    n = n + 1
}
print(out)
""",
    "bad type": "let x: number = \"no\"\nprint(x)\n",
    "json": "let made = Json.parse(\"{\\\"a\\\": [1, {\\\"b\\\": null}]}\")\nprint(Json.stringify(made))\n",
}
SERVERS = {
    "benchmarks/http/server.kp": ["/hello", "/json?a=1&b=two", "/file", "/nowhere"],
    "experiments/16-snapshot-start/table.kp": ["/0", "/5", "/399", "/x"],
}
VARY = """
let fixed = [1, 2]
let drawn = Math.random()
let at = Process.now()
print(drawn, at)
"""


def run(*words):
    done = subprocess.run(words, cwd=root, capture_output=True, timeout=60, env={"KHIPU_CHECK": "here", "PATH": "/usr/bin"})
    return done.stdout, done.stderr, done.returncode


def ask(paths, *words):
    port = "18417"
    server = subprocess.Popen(words, cwd=root, env={"PORT": port}, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    answers = []
    try:
        for path in paths:
            for _ in range(200):
                try:
                    with urllib.request.urlopen(f"http://127.0.0.1:{port}{path}", timeout=5) as reply:
                        answers.append((reply.status, reply.headers["content-type"], reply.read()))
                    break
                except urllib.error.HTTPError as error:
                    answers.append((error.code, error.headers["content-type"], error.read()))
                    break
                except OSError:
                    time.sleep(0.02)
    finally:
        server.terminate()
    return answers, server.communicate()[0]


failed = 0
with tempfile.TemporaryDirectory() as place:
    place = pathlib.Path(place)
    files = [p for part in ("examples", "benchmarks") for p in sorted((root / part).rglob("*.kp"))]
    files = [p.relative_to(root) for p in files if p.parts[-2] not in ("http", "web")]
    for name, source in CASES.items():
        files.append(place / f"{name}.kp")
        files[-1].write_text(source)
    files.append(place / "fetch.kp")
    files[-1].write_text((root / "examples/web/fetch.kp").read_text().replace("8080", "18419"))
    frozen = place / "frozen"
    for file in files:
        plain = run(khipu, file, "one", "two")
        froze = run(khipu, "freeze", file, "-o", frozen)
        thawed = run(khipu, "thaw", frozen, "one", "two") if froze[2] == 0 else froze
        same = plain == thawed
        failed += not same
        size = frozen.stat().st_size if froze[2] == 0 else 0
        print("same" if same else "DIFFERENT", plain[2], file.name, file.stat().st_size, size)
        if not same:
            print(plain, thawed, sep="\n")
    notes = place / "notes.kp"
    notes.write_text((root / "examples/web/server.kp").read_text().replace("8080", "18417"))
    for file, paths in {**SERVERS, str(notes): ["/", "/notes", "/nowhere"]}.items():
        plain = ask(paths, khipu, file)
        run(khipu, "freeze", file, "-o", frozen)
        same = plain == ask(paths, khipu, "thaw", frozen) and len(plain[0]) == len(paths)
        failed += not same
        print("same" if same else "DIFFERENT", file, len(plain[0]), "answers")
    vary = place / "vary.kp"
    vary.write_text(VARY)
    run(khipu, "freeze", vary, "-o", frozen)
    one, two = run(khipu, "thaw", frozen), run(khipu, "thaw", frozen)
    fresh = one[2] == two[2] == 0 and one[0].split()[0] != two[0].split()[0]
    failed += not fresh
    print("random numbers are fresh" if fresh else "FROZEN random number")
sys.exit(failed > 0)
