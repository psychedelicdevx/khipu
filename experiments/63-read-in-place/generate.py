"""generate.py <seed> prints a program that reads locals, items and fields and compares them, in every place where the
bytecode reads a value where it lies, with values of the wrong kind among them."""

import random
import sys

WORDS = ["", "a", "b", "ab", "é", "🧶", "name", "a longer text than that", "a longer text then that"]
OPS = ["==", "==", "==", "!=", "!=", "!=", "<", "<=", ">", ">="]
FIELDS = ["name", "count", "more", "flag", "gone"]


class Maker:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = 0
        self.wrong = self.r.choice([0, 0, 0, 0.003, 0.01, 0.04])

    def fresh(self, stem):
        self.n += 1
        return f"{stem}{self.n}"

    def text(self):
        return f'"{self.r.choice(WORDS)}"'

    def number(self):
        return self.r.choice(["0", "1", "2"] if self.r.random() >= self.wrong else ["-1", "0.5", "7", "(0 / 0)"])

    def scalar(self):
        return self.r.choice([self.text, self.text, self.number, lambda: self.r.choice(["none", "true", "false"])])()

    def pair(self):
        return f"[{self.text()}, {self.number()}, {self.scalar()}]"

    def record(self):
        names = FIELDS[:4]
        if self.r.random() < 0.3:
            self.r.shuffle(names)
        cells = {"name": self.text, "count": self.number, "more": self.r.choice([self.pair, self.scalar]), "flag": lambda: self.r.choice(["true", "false"])}
        return "{ " + ", ".join(f"{name}: {cells[name]()}" for name in names) + " }"

    def struct(self):
        return "Thing " + self.record()

    def items(self):
        make = self.r.choice([self.text, self.number, self.scalar, self.pair, self.record])
        return "[" + ", ".join(make() for _ in range(self.r.randint(1, 4))) + "]"

    def value(self, kind):
        if self.r.random() < self.wrong:
            kind = self.r.choice(["text", "number", "pair", "record", "items", "any"])
        return {"text": self.text, "number": self.number, "pair": self.pair, "record": self.record, "thing": self.r.choice([self.record, self.struct]),
                "items": self.items, "any": self.scalar, "maybe": lambda: self.r.choice(["none", self.record(), self.record()]),
                "key": lambda: self.r.choice(['"name"', '"name"', '"count"', '"more"', '"absent"' if self.r.random() < self.wrong else '"flag"'])}[kind]()

    def name(self, kind):
        names = [name for name, held in self.scope if held == kind]
        if self.r.random() < self.wrong or not names:
            names = [name for name, _ in self.scope]
        return self.r.choice(names)

    def expr(self, kind, depth=2):
        r = self.r
        if r.random() < self.wrong / 2:
            kind = r.choice(["text", "number", "any"])
        plain = [lambda: self.name(kind)] * 3 + [lambda: self.value(kind)]
        if depth == 0:
            return r.choice(plain)()
        inner = depth - 1
        ways = {
            "text": [lambda: f"{self.name('pair')}[0]", lambda: f"{self.name(self.r.choice(['record', 'thing']))}.name", lambda: f'{self.name("record")}["name"]',
                     lambda: f"({self.expr('text', inner)} + {self.expr('text', inner)})", lambda: f'"${{{self.name("any")}}}, ${{{self.name("pair")}[1]}}"',
                     lambda: f"same({self.expr('text', inner)})", lambda: f"{self.name('text')}.replace({self.text()}, {self.name('text')})",
                     lambda: f"{self.name('record')}[{self.name('key')}]"],
            "maybe": [lambda: f"{self.name('record')}[{self.name('key')}]", lambda: f"{self.name('record')}.more"],
            "number": [lambda: f"{self.name('pair')}[1]", lambda: f"{self.name(self.r.choice(['record', 'thing']))}.count", lambda: f"({self.expr('number', inner)} + {self.expr('number', inner)})",
                       lambda: f"({self.expr('number', inner)} * {self.name('number')})", lambda: f"({self.expr('number', inner)} - 1)",
                       lambda: f"same({self.expr('number', inner)})", lambda: f"len({self.name('text')})"],
            "any": [lambda: f"{self.name('pair')}[{self.name('number')}]", lambda: f"{self.name('record')}.more", lambda: f"{self.name('items')}[0]",
                    lambda: f"({self.name('maybe')} ?? {self.expr('any', inner)})", lambda: f"{self.name('maybe')}?.name", lambda: f"same({self.expr('any', inner)})",
                    lambda: f"({self.test(inner)})", lambda: self.choose(inner)],
        }
        return r.choice(plain + ways.get(kind, []) * 2)()

    def choose(self, depth):
        other = self.name(self.r.choice(["text", "number"]))
        change = f"{other} = {self.expr('text', 0)}" if self.r.random() < 0.5 and other in self.own else f"touch({self.name('pair')})"
        return f"(match {self.expr('text', 0)} {{\n        {self.text()} => {self.expr('text', depth)}\n        {self.text()} => {{ {change} }}\n        it => it\n    }})"

    def test(self, depth=1):
        r = self.r
        kind, op = r.choice(["text", "text", "number"]), r.choice(OPS)
        if kind == "text" and r.random() > self.wrong * 2:
            op = r.choice(["==", "!="])
        if r.random() < 0.2:
            left, right = self.expr(r.choice(["any", "maybe", "text", "record"]), depth), "none"
            left, right = (left, right) if r.random() < 0.8 else (right, left)
            op = r.choice(["==", "!="])
        elif r.random() < 0.1:
            left, right, op = f"({self.expr('text', 0)} ?? {self.expr('text', 0)})", self.expr("text", 0), r.choice(["==", "!="])
        else:
            left, right = self.expr(kind, depth), self.expr(kind, r.randint(0, depth))
        one = f"{left} {op} {right}" if r.random() < 0.9 else f"{left} {op} same(\n        {right})"
        if depth and r.random() < 0.25:
            return f"{one} {r.choice(['&&', '||'])} {self.test(0)}"
        return one if r.random() < 0.95 else f"!({one})"

    def step(self, pad, depth):
        r, inner = self.r, pad + "    "
        own = [(name, kind) for name, kind in self.scope if name in self.own]
        kind = r.random()
        if kind < 0.28:
            return f"{pad}if {self.test()} {{\n{self.block(inner, depth - 1)}{pad}}}" + (f" else {{\n{self.block(inner, depth - 1)}{pad}}}\n" if r.random() < 0.4 else "\n")
        if kind < 0.42 and depth:
            name, items = self.fresh("each"), r.choice([self.name("items"), f"[{self.pair()}, {self.name('pair')}, {self.pair()}]", f"[{self.record()}, {self.struct()}, {self.name('record')}]"])
            of = "pair" if items.startswith("[[") else "thing" if items.startswith("[{") else "any"
            before = list(self.scope)
            self.scope.append((name, of))
            self.loops += 1
            body = self.block(inner, depth - 1)
            self.loops -= 1
            self.scope = before
            return f"{pad}for {name} in {items} {{\n{body}{pad}}}\n"
        if kind < 0.52 and own:
            name, held = r.choice(own)
            return f"{pad}{name} = {self.expr(held)}\n"
        if kind < 0.6:
            at, held = r.choice([(0, "text"), (1, "number"), (2, "any"), (self.name("number"), "text")][: 3 if r.random() >= self.wrong else 4])
            return f"{pad}{self.name('pair')}[{at}] = {self.expr(held)}\n"
        if kind < 0.68:
            place = r.choice([f"{self.name('record')}.name", f"{self.name('record')}[{self.text() if r.random() < self.wrong else r.choice(['"name"', '"more"'])}]"])
            return f"{pad}{place} = {self.expr('text')}\n"
        if kind < 0.72:
            return f"{pad}{self.name('record')}.count = {self.expr('number')}\n"
        if kind < 0.76 and self.loops:
            return f"{pad}if {self.test()} {{ {r.choice(['break', 'continue'])} }}\n"
        if kind < 0.8:
            name = self.name(r.choice(["text", "pair", "record"]))
            return f"{pad}let {self.fresh('late')} = fn() -> any {{ return {name} }}\n"
        if kind < 0.88:
            name, held = self.fresh("v"), r.choice(["text", "number", "any", "pair", "record", "thing"])
            line = f"{pad}let {name}: any = {self.expr(held)}\n"
            self.scope.append((name, held))
            self.own.add(name)
            return line
        return f"{pad}print({', '.join(self.expr(r.choice(['text', 'number', 'any'])) for _ in range(r.randint(1, 3)))})\n"

    def block(self, pad, depth):
        before = list(self.scope)
        lines = "".join(self.step(pad, max(depth, 0)) for _ in range(self.r.randint(1, 3) if depth > 0 else 1))
        self.scope = before
        return lines

    def body(self, pad, names):
        self.scope, self.own, self.loops = list(names), {name for name, _ in names}, 0
        lines = "".join(self.step(pad, 2) for _ in range(self.r.randint(3, 8)))
        return lines

    def program(self):
        r = self.r
        kinds = ["text", "text", "number", "pair", "record", "items", "maybe", "key", "any", "thing"]
        parts = ["struct Thing {\n    name: any,\n    count: any,\n    more: any,\n    flag: any,\n}",
                 "fn same(x: any) -> any { return x }", "fn touch(x: any) -> any {\n    x[0] = \"touched\"\n    return x[0]\n}"]
        calls = []
        for _ in range(r.randint(1, 3)):
            name = self.fresh("work")
            params = [(self.fresh("p"), kind) for kind in kinds]
            parts.append(f"fn {name}({', '.join(f'{param}: any' for param, _ in params)}) -> any {{\n{self.body('    ', params)}    return {self.expr('any')}\n}}")
            calls += [f"{name}({', '.join(self.value(kind) for kind in kinds)})" for _ in range(r.randint(1, 4))]
        r.shuffle(calls)
        if r.random() < 0.4:
            names = [(self.fresh("g"), kind) for kind in kinds]
            parts.append("\n".join(f"let {name}: any = {self.value(kind)}" for name, kind in names))
            parts.append(self.body("", names))
        if r.random() < 0.2:
            parts.append("let done = channel()\nspawn(fn() {\n    send(done, [" + ", ".join(calls[:2]) + "])\n})\nprint(receive(done))")
        turns = r.choice([1, 1, 3, 30])
        shown = "\n".join(f"    print({call})" for call in calls)
        parts.append(f"for turn in range({turns}) {{\n{shown}\n}}")
        return "\n\n".join(parts) + "\n"


if __name__ == "__main__":
    print(Maker(int(sys.argv[1])).program(), end="")
