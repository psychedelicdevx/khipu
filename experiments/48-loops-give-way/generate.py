"""Programs that mix loops, tasks, channels, writes and errors in the middle.

    generate.py folder first last

Writes one program for each number. What a program prints does not depend on
the order in which its tasks run: every task answers on a channel of its own,
the program prints only when it has all answers, and at most one task fails.
"""

import random
import sys
from pathlib import Path

SHARED = """
struct Dot {
    x: number,
    on: bool,
}

let hits = 0
let scale = 3

fn mix(a: number, b: number) -> number
    ensures result < 10007
{
    return (a * scale + b) % 10007
}

fn bump(by: number) -> number {
    hits = hits + by
    return hits % 97
}

fn fib(n: number) -> number {
    if n < 2 {
        return n
    }
    return fib(n - 1) + fib(n - 2)
}

fn climb(n: number) -> number
    requires n >= 0
    ensures result < 10007
{
    let total = 0
    for i in range(n) {
        total = (total + i * scale) % 10007
    }
    return total
}

fn mark(xs: list<number>, at: number) -> number {
    xs[at % len(xs)] = xs[at % len(xs)] + 1
    return xs[at % len(xs)] % 11
}

let questions = channel()

fn echo() {
    while true {
        let asked = receive(questions)
        send(asked.reply, asked.value * 2 + 1)
    }
}

fn ask(value: number) -> number {
    let reply = channel()
    send(questions, { reply: reply, value: value })
    return receive(reply)
}
"""


class Task:
    def __init__(self, rng, fails):
        self.rng, self.fails = rng, fails
        self.names = 0
        self.lines = []

    def name(self, stem):
        self.names += 1
        return f"{stem}{self.names}"

    def number(self, vars):
        r = self.rng
        pick = r.randrange(9)
        v = r.choice(vars)
        if pick < 3:
            return v
        if pick == 3:
            return str(r.randrange(1, 50))
        if pick == 4:
            return f"({v} * {r.randrange(2, 9)})"
        if pick == 5:
            return f"xs[({v} + 3) % len(xs)]"
        if pick == 6:
            return f"ys[({v} + {r.randrange(3, 8)}) % len(ys)]"
        if pick == 7:
            return f"({v} % {r.randrange(2, 30)})"
        return f"({v} + {r.choice(vars)})"

    def step(self, vars, depth, calls):
        r = self.rng
        pick = r.randrange(16 if calls else 11)
        a, b = self.number(vars), self.number(vars)
        if pick < 3:
            return [f"total = (total + {a}) % 1000003"]
        if pick == 3:
            return [f"xs[({r.choice(vars)} + 3) % len(xs)] = ({a} + {b}) % 1009"]
        if pick == 4:
            return [f"if len(ys) < {r.randrange(20, 3000)} {{", f"    push(ys, {a} % 13)", "}"]
        if pick == 5:
            return [f"if {a} % 2 == 0 {{", f"    total = total + 1", "} else {", f"    flag = !flag", "}"]
        if pick == 6:
            return [f"let near = {a}", f"total = (total + near * {b}) % 1000003"]
        if pick == 7:
            return [f"let word = \"n${{{r.choice(vars)}}}!\"", "total = total + len(word)"]
        if pick == 8:
            return [f"if total % {r.randrange(500, 5000)} == {r.randrange(400)} {{", f"    {r.choice(['continue', 'break']) if depth and self.can_skip else 'total = total + 2'}", "}"]
        if pick == 9 and depth < 3:
            return self.loop(vars, depth + 1, r.randrange(1, 12), calls)
        if pick == 10:
            return [f"low = low + {r.choice(['1', '2', '0.5'])}"]
        if pick == 11:
            return [f"total = (total + mix({a}, {b})) % 1000003"]
        if pick == 12:
            return [f"total = total + bump({r.randrange(3)})"]
        if pick == 13:
            return [f"total = total + fib({r.randrange(2, 9)})"]
        if pick == 14:
            return [f"total = total + climb({r.randrange(1, 60)})"]
        if pick == 15:
            return [f"total = total + mark(xs, {r.choice(vars)} + 3)"]
        return [f"total = (total + {a}) % 1000003"]

    def loop(self, vars, depth, turns, calls):
        r = self.rng
        i = self.name("i")
        shape = r.choice(["while", "range", "range", "list", "items"])
        if shape == "items" and depth > 1:
            shape = "range"
        before, self.can_skip = getattr(self, "can_skip", True), shape != "while"
        inner = vars + ([i] if shape != "items" else [])
        body = []
        for _ in range(r.randrange(1, 4)):
            body += self.step(inner, depth, calls and shape != "items")
        if self.fails and depth == 1 and r.random() < 0.7:
            self.fails = False
            at = r.randrange(max(turns, 1))
            bad = r.choice([
                [f"total = total + xs[{i} + len(xs)]"] if shape != "items" else ["total = total + xs[len(xs)]"],
                ["for bad in range(total + 0.5) {", "    total = total + bad", "}"],
                ["xs[0] = xs[0] + 1", "total = total + ys[0 - 1]"],
                ["total = total + climb(0 - 2)"],
            ])
            body += [f"seen = seen + 1", f"if seen > {at} {{"] + ["    " + line for line in bad] + ["}"]
        self.can_skip = before
        if shape == "while":
            head = [f"let {i} = {r.randrange(4)}", f"while {i} < {turns} {{"]
            body += [f"{i} = {i} + 1"]
        elif shape == "range":
            if r.random() < 0.3 and depth == 1:
                end = self.name("end")
                head = [f"let {end} = {turns}", f"for {i} in range({r.randrange(-3, 3)}, {end}) {{"]
                body += [f"{end} = {end} - 1"]
            else:
                head = [f"for {i} in range({turns}) {{"]
        elif shape == "list":
            many = self.name("many")
            head = [
                f"let {many} = [5]", f"for at in range({turns}) {{", f"    push({many}, at)", "}",
                f"for {i} in {many} {{",
            ]
            if r.random() < 0.3:
                body += [f"if len({many}) < {turns + 50} {{", f"    push({many}, total % 7)", "}"]
        else:
            head = [f"for {i} in dots {{"]
            body += [f"{i}.x = ({i}.x + total) % 101", f"if {i}.on {{", f"    total = total + {i}.x", "}"]
        return head + ["    " + line for line in body] + ["}"]

    def write(self, name):
        r = self.rng
        self.lines = [
            "let total = 0", "let seen = 0", "let low = 0", "let flag = false",
            "let xs = [3]", f"for at in range({r.randrange(1, 40)}) {{", "    push(xs, at)", "}",
            "let ys = [4, 1]", "let dots = []",
            f"for at in range({r.randrange(1, 400)}) {{",
            "    push(dots, Dot { x: at, on: at % 3 == 0 })", "}",
        ]
        rounds = r.randrange(1, 4)
        for at in range(rounds):
            turns = int(10 ** r.uniform(1, 5.2))
            calls = r.random() < 0.5
            if calls:
                turns = min(turns, 20000)
            self.can_skip = True
            self.lines += self.loop(["total", "n"], 1, turns, calls)
            if r.random() < 0.4:
                self.lines += ["total = total + ask(total)"]
            if r.random() < 0.3:
                self.lines += [f'let said = "${{total}} ${{flag}} ${{hits}}"', "total = total + len(said)"]
        self.lines += [
            "let sum = 0", "for x in xs {", "    sum = sum + x", "}", "for y in ys {", "    sum = sum + y", "}",
            "for dot in dots {", "    sum = sum + dot.x", "}",
            "send(out, [total, seen, low, flag, sum, len(ys), hits])",
        ]
        return [f"fn {name}(out: channel, n: number) {{"] + ["    " + line for line in self.lines] + ["}", ""]


def program(seed):
    rng = random.Random(seed)
    count = rng.randrange(2, 7)
    failing = rng.randrange(count) if rng.random() < 0.25 else -1
    out = [SHARED]
    for at in range(count):
        out += Task(rng, at == failing).write(f"work{at}")
    out += ["for _ in range(3) {", "    spawn(echo)", "}", "let answers = []"]
    for at in range(count):
        for copy in range(1 if at == failing else rng.randrange(1, 5)):
            out += ["let out = channel()" if at == copy == 0 else "out = channel()", f"spawn(work{at}, out, {rng.randrange(1, 9)})", "push(answers, out)"]
    out += ["let got = []", "for answer in answers {", "    push(got, receive(answer))", "}", "print(got, hits)"]
    return "\n".join(out) + "\n"


folder = Path(sys.argv[1])
folder.mkdir(parents=True, exist_ok=True)
for seed in range(int(sys.argv[2]), int(sys.argv[3])):
    (folder / f"{seed}.kp").write_text(program(seed))
