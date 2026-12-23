"""fuzz.py <programs> <folder> <old binary> <new binary>: programs that hand shared data to many
tasks, change it on both sides, compare it, send it back and drop it. Both must print the same."""

import os
import random
import subprocess
import sys

HEAD = """struct Item {
    name: string,
    tags: any,
    next: any,
}

enum Shape {
    Dot,
    Pair(any, any),
}

fn held(item: any) -> any {
    return item
}
"""


class Program:
    def __init__(self, seed):
        self.pick = random.Random(seed)
        self.names = 0
        self.lines = []

    def leaf(self):
        return self.pick.choice(
            ["none", "true", "false", str(self.pick.randint(-9, 99)), "0.5", '"plain"', '"é\\n"', "word", "long", '"x-${3 * 7}"', "raw"]
        )

    def value(self, known, depth):
        pick = self.pick
        if known and pick.random() < 0.35:
            return pick.choice(known)
        if depth == 0 or pick.random() < 0.2:
            return self.leaf()
        inner = lambda: self.value(known, depth - 1)
        kind = pick.randrange(8)
        if kind == 0:
            return "[" + ", ".join(inner() for _ in range(pick.randint(0, 4))) + "]"
        if kind == 1:
            return "[" + ", ".join(str(pick.randint(0, 9)) for _ in range(pick.randint(1, 5))) + "]"
        if kind == 2:
            fields = pick.sample(["a", "b", "c", "name"], pick.randint(1, 4))
            return "{ " + ", ".join(f"{field}: {inner()}" for field in fields) + " }"
        if kind == 3:
            return f"Item {{ name: {pick.choice(['word', 'long', chr(34) + 'n' + chr(34)])}, tags: {inner()}, next: {inner()} }}"
        if kind == 4:
            return f"Shape.Pair({inner()}, {inner()})"
        if kind == 5:
            return "Shape.Dot"
        if kind == 6:
            return f"range({pick.randint(0, 3)}, {pick.choice([3, 5, 9, 40, 90])}).map(fn(n) {{ return {{ a: n, b: word, c: {self.leaf()} }} }})"
        return f"[true, {pick.choice(['true', 'false'])}]"

    def change(self, name, known, indent):
        pick = self.pick
        fresh = self.value(known, 1)
        return [
            f"{indent}change({name}, {pick.randint(0, 5)}, {fresh})",
            f"{indent}change({pick.choice(known)}, {pick.randint(0, 5)}, {self.leaf()})",
        ]

    def text(self):
        pick = self.pick
        out = [HEAD]
        out.append(
            """fn change(target: any, how: number, value: any) {
    let shown = "${target}"
    if shown.starts_with("[") {
        if how < 3 || target.len() == 0 {
            push(target, value)
        } else {
            target[how % target.len()] = value
        }
    }
    if shown.starts_with("{") {
        let names = keys(target)
        target[names[how % names.len()]] = value
    }
    if shown.starts_with("Item") {
        if how < 3 {
            target.tags = value
        } else {
            target.name = target.name + "+"
        }
    }
}
"""
        )
        out.append('let word = "wo" + "rd"\nlet long = "a longer text, ${word}, that many values hold"\nlet raw = "bytes".to_bytes()')
        known = []
        for at in range(pick.randint(3, 8)):
            out.append(f"let v{at}: any = {self.value(known, 3)}")
            known.append(f"v{at}")
        for _ in range(pick.randint(0, 3)):
            out += self.change(pick.choice(known), known, "")
        used = pick.sample(known, pick.randint(1, len(known)))
        body = ["fn work(at: number, given: any, out: channel) {", "    let seen = []"]
        inside = used + ["given"]
        for _ in range(pick.randint(2, 6)):
            what = pick.randrange(5)
            one, two = pick.choice(inside), pick.choice(inside)
            if what == 0:
                body += self.change(one, inside, "    ")
            elif what == 1:
                body.append(f'    push(seen, "${{{one}}}")')
            elif what == 2:
                body.append(f"    push(seen, [{one}] == [{two}])")
            elif what == 3:
                body.append("    let text = word\n    text = text + at.to_string()\n    push(seen, [text, word])".replace("text", f"t{len(body)}"))
            else:
                body.append(f"    let h{len(body)} = held({one})\n    change(h{len(body)}, at % 6, at)")
        body.append(f"    send(out, {{ at: at, seen: seen, back: [{', '.join(pick.choice(inside) for _ in range(3))}], word: word }})")
        body.append("}")
        out += body
        tasks = pick.randint(2, 30)
        out.append(f"let out = channel()\nfor at in range({tasks}) {{")
        out.append(f"    spawn(work, at, {pick.choice(known)}, out)")
        if pick.random() < 0.5:
            out += self.change(pick.choice(known), known, "    ")
        out.append("}")
        if pick.random() < 0.3:
            out.append(f"{pick.choice(known)} = none")
        out.append(f"let backs: any = range({tasks}).map(fn(n) {{ return none }})")
        out.append(f"for _ in range({tasks}) {{\n    let got = receive(out)\n    backs[got.at] = got\n}}")
        out.append("for got in backs {\n    print(got)\n    change(got.back[0], 4, \"changed\")\n    change(got.back[1], 1, word)\n    print(got.back, got.back == [got.back[0], got.back[1], got.back[2]])\n}")
        out.append("print(" + ", ".join(known) + ")")
        return "\n".join(out) + "\n"


count, folder, binaries = int(sys.argv[1]), sys.argv[2], sys.argv[3:5]
os.makedirs(folder, exist_ok=True)
failed = ended = 0
for seed in range(count):
    path = os.path.join(folder, f"{seed}.kp")
    with open(path, "w") as file:
        file.write(Program(seed).text())
    results = []
    for binary in binaries:
        run = subprocess.run([binary, path], capture_output=True, text=True, timeout=60)
        results.append((run.returncode, run.stdout, run.stderr))
    ended += results[0][0] == 0
    if results[0] != results[1]:
        failed += 1
        print(f"program {seed} differs")
    else:
        os.remove(path)
print(f"{count} programs, {ended} ran to the end, {failed} differ")
