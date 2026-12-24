"""generate.py <seed> prints a program full of chains of + whose operands print, fail, or change what is added to."""

import random
import re
import sys

TEXTS = ['""', '"a"', '"bc"', '"é"', '"🧶"', '", "', '"<b>"', '"a longer text than that, to outgrow any room"']
OTHERS = ["3", "0.5", "-2", "none", "true", "[1, 2]", '["a"]', "{ a: 1 }"]


class Maker:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = 0
        self.wrong = self.r.choice([0, 0, 0.01, 0.03, 0.1])

    def fresh(self, stem):
        self.n += 1
        return f"{stem}{self.n}"

    def one(self, *ways):
        return self.r.choice(ways)

    def line(self, text):
        return re.sub(r"\n *(\w[^\n]* => )", r", \1", text).replace("{, ", "{ ").replace("\n", " ")

    def leaf(self, kind, names):
        r = self.r
        if r.random() < self.wrong:
            kind = "wrong" if r.random() < 0.7 else ("number" if kind == "text" else "text")
        if kind == "text":
            return self.one(r.choice(TEXTS), r.choice(TEXTS), r.choice(names), r.choice(names))
        if kind == "number":
            return self.one(str(r.randint(0, 9)), "n", "count", "n")
        return f"any({r.choice(OTHERS)})"

    def part(self, kind, names, depth):
        r = self.r
        if depth == 0 or r.random() < 0.4:
            return self.leaf(kind, names)
        inner = lambda k=kind: self.chain(k, names, depth - 1)
        flat = lambda k=kind: self.part(k, names, depth - 1)
        ways = [
            lambda: f"say({flat()})",
            lambda: f"say({inner()})",
            lambda: f"change({flat()})",
            lambda: f"grow({flat()})",
            lambda: f"({inner()})",
            lambda: f"match n % 2 {{ 0 => {inner()}, other => {self.one(inner(), flat())} }}",
            lambda: f"match say({flat()}) {{\n    {self.one(*TEXTS) if kind == 'text' else '1'} => {flat()}\n    held => {self.one('held', 'held + ' + flat())}\n}}",
            lambda: f"match change({flat()}) {{\n    held => {inner()}\n}}",
            lambda: f"[{inner()}, {flat()}][{'n' if r.random() < 0.05 else self.one('0', '1')}]",
            lambda: f"({{ a: {inner()} }}).a",
            lambda: f"same(\n    {flat()},\n    {inner()}\n)",
            lambda: f"fn() -> any {{ return {inner()} }}()" if r.random() < 0.3 else f"same({flat()}, {inner()})",
            lambda: f"(any(none) ?? {flat()})",
            lambda: f"same(match n {{ _ => {{ {r.choice(names)} = {self.leaf(kind, names)} }} }}, {flat()})",
        ]
        if kind == "text":
            ways += [
                lambda: '"' + self.one("", "x", ": ") + "${" + self.line(self.one(inner, flat, lambda: inner("number"))()) + "}" + self.one("", "y") + '"',
                lambda: '"${' + self.line(flat()) + "}${" + self.line(flat("number")) + '}"',
                lambda: f"Html.escape({flat()})" if not self.wrong else f"say({flat()})",
                lambda: f"{names[0]}.upper()" if not self.wrong else flat(),
            ]
        else:
            ways += [lambda: f"({flat()} * 2)", lambda: f"({flat()} - {flat()})"]
        if r.random() < self.wrong / 3:
            return self.one("fail()", "[1][7]", "({ a: 1 })[\"b\"]", "none.a" if r.random() < 0.1 else "fail()")
        return r.choice(ways)()

    def chain(self, kind, names, depth, first=None):
        parts = [self.part(kind, names, depth) for _ in range(self.r.choice([1, 2, 2, 3, 3, 4, 6]))]
        text = " + ".join(([first] if first else []) + parts)
        return text

    def statement(self, names, own):
        r = self.r
        kind, name = ("text", r.choice(own)) if r.random() < 0.8 else ("number", "count")
        way = r.random()
        if way < 0.55:
            return f"{name} = {self.chain(kind, names, 2, name)}"
        if way < 0.65:
            return f"{name} = {self.chain(kind, names, 2)}"
        if way < 0.8:
            return f"print({self.chain(kind, names, 2)})"
        if way < 0.9:
            fresh = self.fresh("v")
            return f"let {fresh} = {self.chain(kind, names, 2)}\nprint({fresh})\n{fresh} = {fresh} + {self.leaf(kind, names)} + {self.leaf(kind, names)}\nprint({fresh})"
        return f"if {self.chain('text', names, 1)} == {self.chain('text', names, 1)} {{\n    print(\"same\")\n}}"

    def block(self, names, own, count):
        lines = []
        for _ in range(count):
            lines.append(self.statement(names, own))
            if self.r.random() < 0.4:
                lines.append(f"print({', '.join(names)}, count)")
        return "\n".join(lines)

    def function(self):
        r = self.r
        name = self.fresh("work")
        names = ["out", "word", "shared", "top"]
        held = r.random() < 0.3
        body = self.block(names, ["out", "out", "word", "shared", "top"], r.randint(2, 6))
        head = "let out: any = " + self.one('""', '"start"', "word") + "\nlet count: any = n"
        if held:
            head += "\nlet later = fn() -> any { return out + word + \"!\" }"
            body += "\nprint(later())"
        body = body.replace("\n", "\n    ")
        turns = r.choice([1, 2, 3])
        loop = f"for turn in range({turns}) {{\n    {body}\n}}" if r.random() < 0.6 else body
        inside = (head + "\n" + loop + "\nreturn out + word + \"\"").replace("\n", "\n    ")
        return name, f"fn {name}(word: any, n: any) -> any {{\n    {inside}\n}}"

    def program(self):
        r = self.r
        parts = [
            "fn any(x: any) -> any {\n    return x\n}",
            "fn say(x: any) -> any {\n    print(\"say\", x)\n    return x\n}",
            "fn same(a: any, b: any) -> any {\n    return b\n}",
            f"let shared: any = {r.choice(TEXTS)}\nlet top: any = {r.choice(TEXTS)}\nlet count: any = 1\nlet n: any = {r.randint(0, 3)}",
            f"fn change(x: any) -> any {{\n    shared = {r.choice(TEXTS)}\n    count = {r.randint(0, 9)}\n    return x\n}}",
            f"fn grow(x: any) -> any {{\n    shared = shared + {r.choice(TEXTS)} + {r.choice(TEXTS)}\n    top = top + {r.choice(TEXTS)}\n    return x\n}}",
            "fn fail() -> any {\n    print(\"before\")\n    return any([1])[5]\n}",
        ]
        calls = []
        for _ in range(r.randint(1, 3)):
            name, text = self.function()
            parts.append(text)
            call = f"{name}({r.choice(TEXTS)}, {r.randint(0, 5)})"
            if r.random() < 0.15:
                done = self.fresh("done")
                call = f"let {done} = channel()\nspawn(fn() {{ send({done}, {call}) }})\nprint(receive({done}))"
            else:
                call = f"print({call})"
            calls.append(call)
        parts.append("let own: any = \"\"\n" + self.block(["own", "shared", "top"], ["own", "shared", "top"], r.randint(1, 5)))
        parts += calls
        parts.append("print(own, shared, top, count)")
        return "\n\n".join(parts) + "\n"


if __name__ == "__main__":
    print(Maker(int(sys.argv[1])).program(), end="")
