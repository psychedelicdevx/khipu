"""generated.py <before> <after> <programs> [first seed]

Runs programs made at random with two builds and stops at the first that differs. They mix
characters of one to four bytes in texts up to about 3,000 characters, grow them in place,
share them, drop them for others of the same size, read them by index in every direction,
several at a time and in tasks, and cut them. Some end by asking for a place outside."""

import random
import subprocess
import sys
import tempfile
from pathlib import Path

LETTERS = ["abcdefgh ", "aé", "日本語", "🦙🧶", "aß한x🦙 ", "0123456789", "\\n\\t", "e\u0301"]
TEXTS = 7
HEAD = """fn forwards(text: string, start: number, step: number) -> string {
    let seen = ""
    let i = start
    while i < len(text) {
        seen = seen + text[i]
        i = i + step
    }
    return seen
}

fn backwards(text: string, step: number) -> string {
    let seen = ""
    let i = len(text) - 1
    while i >= 0 {
        seen = "${seen}${text[i]}"
        i = i - step
    }
    return seen
}

fn together(a: string, b: string, c: string) -> number {
    let same = 0
    let i = 0
    while i < len(a) && i < len(b) {
        if a[i] == b[len(b) - 1 - i] {
            same = same + 1
        }
        if i < len(c) && c[i] == a[i] {
            same = same + 2
        }
        i = i + 1
    }
    return same
}

fn cuts(text: string, width: number) -> list<string> {
    let out: list<string> = []
    let i = 0
    while i < len(text) {
        out.push(text.slice(i, i + width))
        i = i + width
    }
    return out
}

fn grown(text: string, piece: string, letters: number) -> string {
    while len(text) < letters {
        text = text + piece
        if len(text) > 70 && text[len(text) - 1] == text[65] {
            text = text + "é" + piece
        }
    }
    return text
}

fn work(inbox: channel, outbox: channel) {
    while true {
        let text = receive(inbox)
        if text == none {
            return
        }
        send(outbox, "${forwards(text, 0, 1) == text} ${backwards(text, 3)} ${len(text)}")
    }
}

let inbox = channel()
let outbox = channel()
spawn(work, inbox, outbox)
spawn(work, inbox, outbox)
"""


class Maker:
    def __init__(self, seed):
        self.random = random.Random(seed)
        self.lines = []

    def var(self):
        return f"s{self.random.randrange(TEXTS)}"

    def literal(self, most=90):
        r = self.random
        letters = "".join(r.sample(LETTERS, r.randrange(1, 4))) if r.random() < 0.7 else r.choice(LETTERS)
        letters = letters.replace("\\n", "\n").replace("\\t", "\t")
        text = "".join(r.choice(letters) for _ in range(r.randrange(most)))
        return '"' + text.replace("\n", "\\n").replace("\t", "\\t") + '"'

    def place(self):
        r = self.random
        return r.choice([r.randrange(-90, 90), r.randrange(-1500, 1500), r.choice([0, 63, 64, 65, 127, 128, 129, -1, -64])])

    def text(self):
        r, v = self.random, self.var
        return r.choice([
            v, v, self.literal,
            lambda: f"{self.literal()}.repeat({r.randrange(1, 30)})",
            lambda: f'"{r.choice(["", "é", "ab"])}${{{v()}}}{r.choice(["", "🦙", " "])}${{{v()}}}"',
            lambda: f"{v()}.slice({self.place()}, {self.place()})",
            lambda: f"{v()}.slice({self.place()}, {self.place()})",
            lambda: f"grown({v()}, {self.literal(9)[:-1]}x\", {r.randrange(400)})",
            lambda: f"{v()}.{r.choice(['upper', 'lower', 'trim'])}()",
            lambda: f"{v()}.replace({self.literal(3)}, {self.literal(3)})",
            lambda: f"kept[{r.randrange(3)}]",
        ])()

    def step(self):
        r, v = self.random, self.var
        a = v()
        return r.choice([
            lambda: f"{a} = {self.text()}",
            lambda: f"{a} = {self.text()}",
            lambda: f"{a} = {a} + {self.text()}",
            lambda: f"{a} = {a} + {self.literal(5)}\nprint(len({a}))\n{a} = {a} + {self.literal(5)}\nprint(len({a}), {a}.slice(-3, 100000))",
            lambda: f"print(len({a}))\n{a} = {a} + {self.text()} + {self.literal(5)}\nprint(len({a}), {a}.slice(-3, 100000), forwards({a}, {r.randrange(200)}, {r.randrange(1, 9)}))",
            lambda: f"let same{len(self.lines)} = {a}.{r.choice(['trim()', 'replace(' + self.literal(3) + ', ' + self.literal(3) + ')'])}\nprint(len({a}))\n{a} = {a} + {self.literal(9)} + {v()}\nprint(forwards(same{len(self.lines)}, 0, 1) == same{len(self.lines)}, len(same{len(self.lines)}), len({a}))",
            lambda: f"{a} = Html.escape({v()}) + {self.literal(5)} + {v()}\nprint(len({a}), backwards({a}, {r.randrange(1, 90)}))",
            lambda: f"let old{len(self.lines)} = {a}\n{a} = {a} + {self.literal(9)}\nprint(len(old{len(self.lines)}), len({a}))",
            lambda: f"print(forwards({a}, {r.randrange(200)}, {r.randrange(1, 90)}))",
            lambda: f"print(forwards({a}, 0, 1) == {a}, backwards({a}, {r.randrange(1, 90)}))",
            lambda: f"print(together({a}, {v()}, {v()}))",
            lambda: f'print(cuts({a}, {r.randrange(1, 200)}).join("|"))',
            lambda: f"print(cuts({a}, {r.randrange(1, 100)}).map(fn(part) {{ return len(part) }}))",
            lambda: f"kept[{r.randrange(3)}] = {a}",
            lambda: f"if len({a}) > 0 {{ print({a}[len({a}) - 1], {a}[floor_half(len({a}))]) }}",
            lambda: f"for c in {a}.slice({self.place()}, {self.place()}) {{ if {v()}.index_of(c) == 70 {{ print(c) }} }}",
            lambda: f"print({a}.index_of({self.literal(3)}), {a} == {v()})",
            lambda: f"send(inbox, {a})\nsend(inbox, {v()})\nlet both{len(self.lines)} = [receive(outbox), receive(outbox)]\nprint(both{len(self.lines)}.sorted())",
            lambda: f"fn held{len(self.lines)}() -> string {{ return {a} + \"!\" }}\nprint(len(held{len(self.lines)}()), len({a}))",
        ])()

    def program(self):
        r = self.random
        self.lines += [f"let s{at} = {self.literal(300)}" for at in range(TEXTS)]
        self.lines.insert(0, f'let kept: list<string> = ["", {self.literal()}, {self.literal(200)}]')
        self.lines.insert(0, "fn floor_half(n: number) -> number { return (n - n % 2) / 2 }")
        for _ in range(40):
            self.lines.append(self.step())
            if r.random() < 0.5:
                self.lines += [f"s{at} = s{at}.slice(0, 3000)" for at in range(TEXTS)]
        self.lines.append(f"print({', '.join(f's{at}, len(s{at})' for at in range(TEXTS))})")
        self.lines.append("send(inbox, none)\nsend(inbox, none)")
        if r.random() < 0.4:
            a = self.var()
            self.lines.append(f"print({a}[{r.choice([f'len({a})', '0 - 1', '0.5', '100000', f'len({a}) + 64', f'{a}'])}])")
        return HEAD + "\n".join(self.lines) + "\n"


def run(binary, path):
    done = subprocess.run([binary, path], capture_output=True, timeout=60)
    return done.returncode, done.stdout, done.stderr


def main():
    before, after, programs = sys.argv[1], sys.argv[2], int(sys.argv[3])
    first = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    path = Path(tempfile.mkdtemp()) / "one.kp"
    failed = size = 0
    for seed in range(first, first + programs):
        path.write_text(Maker(seed).program())
        old, new = run(before, path), run(after, path)
        failed += old[0] != 0
        size += len(old[1])
        if old != new:
            sys.exit(f"seed {seed} differs, see {path}\n{old}\n{new}"[:3000])
    print(f"{programs} programs, {failed} of them end with an error, {size} bytes of output, all the same")


main()
