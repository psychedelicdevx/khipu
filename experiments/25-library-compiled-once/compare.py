"""Runs the same programs with two builds of Khipu and lists every difference.

python3 compare.py <before> <after> [part of a program's name]
"""
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BEFORE, AFTER = (str(Path(path).resolve()) for path in sys.argv[1:3])
ONLY = sys.argv[3] if len(sys.argv) > 3 else ""
WAYS = [["--allow", "file=."], ["check"], ["--json", "check"], ["test", "--allow", "file=."], ["api"]]

SETS = {
    "module_method": {
        "main.kp": 'import { twice } from "m.kp"\nprint(twice([1, 2]))\nprint(twice([]))',
        "m.kp": "fn twice(xs: list<number>) -> list<number> { return xs.map(fn(x) { return x * 2 }).reversed() }",
    },
    "module_shadow": {
        "main.kp": 'import m from "m.kp"\nfn len(x: any) -> number { return 99 }\nprint(m.size([1, 2]), [1].len(), m)',
        "m.kp": "fn size(xs: any) -> number { return xs.len() }",
    },
    "module_exports_library_names": {
        "main.kp": 'import m from "m.kp"\nprint(m)\nprint(m.input)',
        "m.kp": "fn input(p: string) -> string { return p }\nfn mine() { return input(\"a\").upper() }\nlet a = mine()",
    },
    "module_no_such_method": {
        "main.kp": 'import { go } from "m.kp"\ngo([1])',
        "m.kp": "fn go(xs: any) { xs.nothing() }",
    },
    "task_methods": {
        "main.kp": 'fn work(c: channel, x: any) { send(c, x.sorted().map(fn(v) { return v * 2 }).join("+")) }\n'
        "let c = channel()\nfor i in range(3) { spawn(work, c, [3, i]) }\nlet out = []\n"
        "for i in range(3) { push(out, receive(c)) }\nprint(out.sorted())",
    },
    "task_shadow": {
        "main.kp": "fn len(x: any) -> number { return 7 }\nfn work(c: channel) { send(c, [1].len()) }\n"
        "let c = channel()\nspawn(work, c)\nprint(receive(c), [1].len())",
    },
    "own_response": {
        "main.kp": 'struct Response { status: number, body: any, headers: record, more: number? }\n'
        'let r = Response.text("hi")\nprint(r)',
    },
    "own_response_through_cookie": {
        "main.kp": 'struct Response { status: number }\nprint(Cookie.set(Response { status: 1 }, "a", "b", {}))',
    },
    "own_enum": {"main.kp": "enum Math { Pi, E }\nprint(Math.Pi)\nprint(Math.sqrt(4))"},
    "later": {"main.kp": "print(input)\nlet input = 3\nprint(input)"},
    "later_local": {"main.kp": "fn f() { return Math }\nlet Math = 3\nprint(f())"},
    "any_method": {"main.kp": 'fn f(x: any) { return x.upper() }\nprint(f("a"))\nprint(f(1))'},
    "holes": {"main.kp": "let a: string = ?\nlet b: number = [1].map(?)\nfn f(x: list<string>) -> string { return ? }"},
    "hole_after_shadow": {"main.kp": "fn input(x: number) -> string { return \"a\" }\nlet a: string = ?"},
    "uses": {"main.kp": 'fn f() uses File { return Http.get("x") }\nfn g() { return File.read("a") }'},
    "library_error": {"main.kp": 'fn go() {\n    return [1, "a"].sum()\n}\ngo()'},
    "contract": {"main.kp": 'fn f(x: number) -> number\n    requires x.min(3) == 3\n    ensures result.max(1) > 0\n    example f(4) == 4\n{ return x }\nprint(f(4))\nf(1)'},
    "types_in_text": {"main.kp": 'let xs: list<Request> = []\nfn f(r: Response?) -> Database? { return none }\nprint(xs, f(none), "${[1].len()}")'},
    "struct_as_value": {"main.kp": "let h = Http\nlet m = [Math]\nprint(h, m[0].sqrt(9))\nmatch 3 { n => print(n.sqrt()) }"},
}
TYPED = [
    "let x = [1, 2]\nx.map(fn(v) { return v * 2 })\nx.nothing()\nx.len()\n",
    "fn match_path(p: number) -> number { return p }\nHttp.router([], none)\nmatch_path(3)\n",
    "fn len(x: any) -> number { return 9 }\n[1].is_empty()\n[1].len()\nResponse.text(\"a\").ok()\n",
    "struct Response { a: number }\nResponse { a: 1 }\nLimit.check\nResponse.text(\"a\")\n?\ninput\n",
]


def programs():
    for name, files in SETS.items():
        yield name, files
    for path in sorted([*ROOT.glob("examples/*.kp"), *ROOT.glob("src/*.kp")]):
        yield path.name, {"main.kp": path.read_text()}
    yield "modules", {path.name: path.read_text() for path in ROOT.glob("examples/modules/*.kp")}
    pages = [*ROOT.glob("*.md"), *ROOT.glob("docs/*.md"), *ROOT.glob("book/**/*.md"), *ROOT.glob("site/**/*.md")]
    for page in sorted(pages):
        for at, body in enumerate(re.findall(r"^```(?:js|khipu|kp)[^\n]*\n(.*?)^```", page.read_text(), re.M | re.S)):
            yield f"{page.relative_to(ROOT)}-{at}", {"main.kp": body}
    for path in sorted(ROOT.glob("src/**/tests.rs")):
        for at, text in enumerate(re.findall(r'"((?:[^"\\]|\\.)*)"', path.read_text())):
            text = re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m[1], m[1]), text)
            if re.search(r"[(=]", text) and "sleep" not in text:
                yield f"{path.relative_to(ROOT)}-{at}", {"main.kp": text}


def answer(binary, files, way, typed=None):
    folder = Path(tempfile.mkdtemp())
    try:
        for name, source in files.items():
            (folder / name).write_text(source)
        words = [binary, *way] + ([] if typed else ["main.kp"])
        done = subprocess.run(words, cwd=folder, input=typed or "", capture_output=True, text=True, timeout=10)
        return done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired:
        return "timeout"
    finally:
        shutil.rmtree(folder)


def compare(job):
    name, files, way, typed = job
    before, after = (answer(binary, files, way, typed) for binary in (BEFORE, AFTER))
    if before == after == "timeout":
        return name, way, "both run longer than ten seconds"
    if before == after or answer(BEFORE, files, way, typed) != before:
        return (name, way, None) if before == after else (name, way, "changes between two runs of the same build")
    return name, way, f"before {before}\n   after  {after}"


jobs = [(name, files, way, None) for name, files in programs() for way in WAYS]
jobs += [(f"typed-{at}", {}, [], typed) for at, typed in enumerate(TYPED)]
jobs = [job for job in jobs if ONLY in job[0]]
with ThreadPoolExecutor(4) as pool:
    found = [result for result in pool.map(compare, jobs) if result[2]]
for name, way, what in found:
    print(f"{name} {' '.join(way)}\n   {what}")
print(f"{len(jobs)} runs, {len(found)} differ")
