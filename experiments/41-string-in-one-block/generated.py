"""generated.py <before> <after> <programs> [first seed]

Runs programs made at random with two builds and stops at the first that differs. They build,
share, append to, cut, compare and print strings, use them as keys, keep them in lists, records,
closures and structs, and send them to tasks and back."""

import random
import subprocess
import sys
import tempfile
from pathlib import Path

PIECES = ["", "a", "ab", " ", "é", "ß", "日本", "🦙", "x,y", "\\n", "0123456789", "Ünï", "name", "a longer piece of text ", "-" * 15, "-" * 16, "-" * 17, "z" * 40]
KEYS = ["name", "é", "日本", "note"]
HEAD = """struct Card {
    title: string,
    body: string,

    fn both(self) -> string {
        return self.title + self.body
    }
}

fn join(a: string, b: string) -> string {
    return a + b
}

fn grow(text: string, times: number) -> string {
    for i in range(times) {
        text = text + "${i}é"
    }
    return text
}

fn work(inbox: channel, outbox: channel) {
    let seen = ""
    while true {
        let text = receive(inbox)
        if text == none {
            return
        }
        seen = seen + text
        send(outbox, [text, text + "!", "${seen.len()}"])
    }
}

let inbox = channel()
let outbox = channel()
spawn(work, inbox, outbox)
"""


class Maker:
    def __init__(self, seed):
        self.random = random.Random(seed)
        self.lines = []
        self.depth = 0
        self.made = 0

    def add(self, line):
        self.lines.append("    " * self.depth + line)

    def var(self):
        return f"s{self.random.randrange(5)}"

    def literal(self):
        return '"' + self.random.choice(PIECES) + '"'

    def text(self, depth=0):
        r, v = self.random, self.var
        ways = [
            v, v, v, self.literal,
            lambda: f'"{r.choice(PIECES)}${{{v()}}}{r.choice(PIECES)}${{{r.choice(["1.5", "true", "none", "[1, 2]", v(), "0 - 7"])}}}"',
            lambda: f"{v()}.slice({r.randrange(-6, 6)}, {r.randrange(-6, 30)})",
            lambda: f"{v()}.{r.choice(['upper', 'lower', 'trim'])}()",
            lambda: f"{v()}.replace({self.literal()}, {self.literal()})",
            lambda: f"join({v()}, {v()})",
            lambda: f"(words.last() ?? {v()})",
            lambda: f"(words.first() ?? {v()})",
            lambda: f'words.join({self.literal()}).slice(0, 200)',
            lambda: f'book["{r.choice(KEYS)}"]',
            lambda: "card.both().slice(0, 300)",
            lambda: "card.title",
            lambda: f"Json.stringify([{v()}.slice(0, 40)])",
            lambda: f"grow({v()}, {r.randrange(6)}).slice(0, 300)",
            lambda: "held()",
        ]
        made = r.choice(ways)()
        return f"{made} + {self.text(depth + 1)}" if depth < 2 and r.random() < 0.3 else made

    def step(self):
        r, v = self.random, self.var
        kind = r.randrange(17)
        if kind < 4:
            self.add(f"{v()} = {self.text()}")
        elif kind < 6:
            name = v()
            self.add(f"{name} = {name} + {self.text()}")
        elif kind == 6:
            a, b = r.sample(range(5), 2)
            self.add(f"s{a} = s{b}")
            self.add(f"s{a} = s{a} + {self.literal()}")
            self.add(f"print(s{b}, s{a} == s{b})")
        elif kind == 7:
            self.add(f"words.push({self.text()})")
        elif kind == 8:
            self.add(f"words = {v()}.{r.choice(['split(' + self.literal() + ')', 'chars()', 'lines()'])}.slice(0, 20)")
        elif kind == 9:
            self.add(f'book["{r.choice(KEYS)}"] = {self.text()}')
        elif kind == 10:
            self.add(f"card.{r.choice(['title', 'body'])} = {self.text()}")
        elif kind == 11:
            self.add(f"send(inbox, {self.text()})")
            self.add("words = receive(outbox)")
        elif kind == 12:
            self.add(f"print({self.text()} == {self.text()}, {v()}.len(), {v()}.contains({self.literal()}), {v()}.index_of({self.literal()}))")
        elif kind == 13:
            self.add("print(words.sorted(), book, card)")
        elif kind == 14 and self.depth < 2:
            self.made += 1
            self.add(f"for i{self.made} in range({r.randrange(1, 9)}) {{")
            self.block()
        elif kind == 15 and self.depth < 2:
            self.made += 1
            self.add(f"for c{self.made} in {v()}.slice(0, 12) {{")
            self.depth += 1
            self.add(f"s0 = c{self.made} + s0")
            self.depth -= 1
            self.block()
        elif kind == 16:
            self.add(f"let back = Json.parse(Json.stringify({{ a: {v()}, b: words }}))")
            self.add(f"{v()} = back.a")

    def block(self):
        self.depth += 1
        self.add("s1 = s1.slice(0, 500)")
        for _ in range(self.random.randrange(1, 5)):
            self.step()
        for at in range(5):
            self.add(f"s{at} = s{at}.slice(0, 400)")
        self.depth -= 1
        self.add("}")

    def program(self):
        for at in range(5):
            self.add(f"let s{at} = {self.literal()}")
        self.add("let words: list<string> = []")
        self.add('let book: record = Json.parse("{' + ",".join(f'\\"{key}\\":\\"\\"' for key in KEYS) + '}")')
        self.add('let card = Card { title: "t", body: "" }')
        self.add("fn held() -> string { return s3 }")
        for _ in range(45):
            self.step()
        for _ in range(2):
            self.add("print(s0, s1, s2, s3, s4)")
        self.add('print(keys(book), "${book}", words, card)')
        self.add("send(inbox, none)")
        return HEAD + "\n".join(self.lines) + "\n"


def run(binary, path):
    done = subprocess.run([binary, path], capture_output=True, timeout=60)
    return done.returncode, done.stdout, done.stderr


def main():
    before, after, programs = sys.argv[1], sys.argv[2], int(sys.argv[3])
    first = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    folder = Path(tempfile.mkdtemp())
    path = folder / "one.kp"
    failed = 0
    size = 0
    for seed in range(first, first + programs):
        path.write_text(Maker(seed).program())
        old, new = run(before, path), run(after, path)
        failed += old[0] != 0
        size += len(old[1])
        if old != new:
            sys.exit(f"seed {seed} differs, see {path}\n{old}\n{new}"[:3000])
    print(f"{programs} programs, {failed} of them end with an error, {size} bytes of output, all the same")


main()
