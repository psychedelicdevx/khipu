"""generate.py <seed> prints a program made to upset what the interpreter remembers about a place in the code."""

import random
import sys

WORDS = ["", "a", "b", "ab", "ba", "é", "é", "🧶", "name", "a longer text than that", "a longer text then that"]


class Maker:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.fields = self.r.sample(["id", "name", "size", "more", "at", "len"], self.r.randint(3, 6))
        self.structs = []
        self.n = 0

    def fresh(self, stem):
        self.n += 1
        return f"{stem}{self.n}"

    def text(self):
        return f'"{self.r.choice(WORDS)}"'

    def scalar(self):
        r = self.r
        return r.choice([lambda: str(r.randint(-3, 9)), lambda: str(r.randint(0, 9) + 0.5), self.text, self.text,
                         lambda: r.choice(["true", "false", "none"])])()

    def value(self, depth=2):
        r = self.r
        if depth == 0 or r.random() < 0.45:
            return self.scalar()
        return r.choice([self.record, self.struct, self.list, self.parsed])(depth - 1)

    def list(self, depth=1):
        r = self.r
        kind = r.random()
        if kind < 0.3:
            return "[" + ", ".join(str(r.randint(0, 9)) for _ in range(r.randint(0, 5))) + "]"
        if kind < 0.5:
            return "[" + ", ".join(self.text() for _ in range(r.randint(1, 4))) + "]"
        return "[" + ", ".join(self.value(depth) for _ in range(r.randint(1, 4))) + "]"

    def record(self, depth=1):
        r = self.r
        names = r.sample(self.fields, len(self.fields) - (r.random() < 0.04))
        cells = [f"{name}: {self.held(name, depth)}" for name in names]
        return "{ " + ", ".join(cells) + " }"

    def held(self, name, depth):
        if name == "len":
            return f"fn() -> number {{ return {self.r.randint(20, 40)} }}"
        if name in ("id", "size"):
            return str(self.r.randint(0, 9))
        return self.value(depth)

    def parsed(self, depth=1):
        r = self.r
        names = [name for name in self.fields if name != "len"]
        cells = [f'\\"{r.choice(names)}\\": {r.randint(0, 9)}' for _ in range(r.randint(2, 6))]
        return 'Json.parse("{' + ", ".join(cells) + '}")'

    def struct(self, depth=1):
        name, fields = self.r.choice(self.structs)
        fields = self.r.sample(fields, len(fields))
        return f"{name} {{ " + ", ".join(f"{field}: {self.held(field, depth)}" for field in fields) + " }"

    def define(self):
        r = self.r
        name = self.fresh("S")
        fields = [field for field in self.fields if field != "len"]
        r.shuffle(fields)
        lines = [f"    {field}: any," for field in fields]
        methods = ["len"] * (r.random() < 0.97) + r.sample(["show", "first"], r.randint(0, 2))
        r.shuffle(methods)
        bodies = {
            "len": f"    fn len(self) -> number {{\n        return {r.randint(50, 90)}\n    }}",
            "show": f"    fn show(self) -> string {{\n        return \"{name}\" + \"${{self.{fields[0]}}}\"\n    }}",
            "first": f"    fn first(self) -> any {{\n        return self.{r.choice(fields)}\n    }}",
        }
        self.structs.append((name, fields))
        return f"struct {name} {{\n" + "\n".join(lines) + "\n\n" + "\n\n".join(bodies[m] for m in methods) + "\n}"

    def reader(self):
        r = self.r
        name, field = self.fresh("read"), r.choice([field for field in self.fields if field != "len"])
        body = r.choice([
            f"    return thing.{field}",
            f"    let held = thing.{field}\n    if held == {self.text()} {{\n        return 1\n    }}\n    return held",
            f"    thing.{field} = {self.scalar()}\n    return thing.{field}",
            f'    return thing["{field}"]',
        ])
        return name, f"fn {name}(thing: any) -> any {{\n{body}\n}}"

    def caller(self):
        r = self.r
        name = self.fresh("call")
        kinds = {
            "text": ["thing.len()", "thing.is_empty()", "thing.upper()", f"thing.repeat({r.randint(0, 3)})", "thing.trim().len()",
                     f"thing.contains({self.text()})", f"thing.starts_with({self.text()})", f"thing.index_of({self.text()})",
                     "thing.slice(0, 1)", "Json.stringify(thing)", f"thing.split({self.text()})", "thing.chars()", "thing.to_number()"],
            "list": ["thing.len()", "thing.first()", "thing.last()", "thing.reversed()", f"thing.contains({self.scalar()})",
                     f"thing.index_of({self.scalar()})", "thing.slice(0, 1)", f"thing.join({self.text()})", "Json.stringify(thing)",
                     "thing.concat(thing)", "[thing.push(1), thing.len()]", "thing.pop()"],
            "struct": ["thing.len()"],
        }
        if r.random() < 0.04:
            self.shape = r.choice([*kinds])
        call = r.choice(kinds.get(self.shape, ["thing.len()"]))
        if r.random() < 0.03:
            call = r.choice(["thing.sum()", "thing.repeat(-1)", "thing.show()", "thing.sorted()", "thing.missing()", "thing.first(1)"])
        body = r.choice([f"    return {call}", f"    let own = {r.randint(1, 9)}\n    let got = {call}\n    return [own, got]"])
        return name, f"fn {name}(thing: any) -> any {{\n{body}\n}}"

    def compare(self):
        r = self.r
        op = r.choice(["==", "!="]) if r.random() < 0.97 else "<"
        const = self.text() if r.random() < 0.95 else self.scalar()
        left, right = r.choice([("a", "b"), ("a", const), ("b", "a")])
        name = self.fresh("same")
        body = r.choice([
            f"    if {left} {op} {right} {{\n        return 1\n    }}\n    return 0",
            f"    return {left} {op} {right}",
            f"    let n = 0\n    while {left} {op} {right} && n < 3 {{\n        n = n + 1\n    }}\n    return n",
        ])
        return name, f"fn {name}(a: any, b: any) -> any {{\n{body}\n}}"

    def program(self):
        r = self.r
        self.shape = r.choice(["text", "list", "struct", "record", "record", "mixed"])
        if r.random() < 0.6 and "len" not in self.fields:
            self.fields.append("len")
        parts = [self.define() for _ in range(r.randint(2, 4))]
        readers = [self.reader() for _ in range(r.randint(1, 3))]
        callers = [self.caller() for _ in range(r.randint(1, 3))]
        compares = [self.compare() for _ in range(r.randint(1, 2))]
        parts += [text for _, text in readers + callers + compares]
        things = [self.value(2) for _ in range(r.randint(2, 7))]
        make = {"text": lambda _: self.text(), "list": self.list, "struct": self.struct, "record": self.record}
        if self.shape in make:
            things = [make[self.shape](1) for _ in things]
        else:
            things = [r.choice([self.record, self.struct])(1) for _ in things]
        if r.random() < 0.06:
            things.append(self.value(1))
        parts.append("let things: list<any> = [" + ",\n    ".join(things) + "]")
        texts = [self.text() for _ in range(r.randint(2, 5))]
        parts.append("let texts: list<any> = [" + ", ".join(texts + r.sample(["none", "texts0"], 1)) + "]")
        parts[-1] = 'let texts0 = "a" + "b"\n' + parts[-1]
        steps = []
        for _ in range(r.randint(2, 5)):
            kind = r.random()
            if kind < 0.35 and self.shape not in ("text", "list"):
                steps.append(f"for thing in things {{\n    print({r.choice(readers)[0]}(thing))\n}}")
            elif kind < 0.65 and (self.shape != "record" or "len" in self.fields):
                steps.append(f"for thing in things {{\n    print({r.choice(callers)[0]}(thing))\n}}")
            elif kind < 0.9:
                steps.append(f"for a in texts {{\n    for b in texts {{\n        print({r.choice(compares)[0]}(a, b))\n    }}\n}}")
            else:
                name = r.choice(callers if self.shape in ("text", "list") else readers)[0]
                done = self.fresh("done")
                steps.append(f"let {done} = channel()\nspawn(fn() {{\n    let all: list<any> = []\n    for thing in things {{\n"
                             f"        all.push({name}(thing))\n    }}\n    send({done}, all.len())\n}})\nprint(receive({done}))")
        if r.random() < 0.5:
            r.shuffle(steps)
        body = "\n".join(steps)
        turns = r.choice([1, 2, 2, 3, 40])
        shown = "\n".join("    " + line for line in body.split("\n"))
        if turns > 1:
            shown = f"for turn in range({turns}) {{\n{shown}\n}}"
        else:
            shown = body
        return "\n\n".join(parts + [shown, "print(things, texts)"]) + "\n"


if __name__ == "__main__":
    print(Maker(int(sys.argv[1])).program(), end="")
