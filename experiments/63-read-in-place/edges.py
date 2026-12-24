"""edges.py <seed> prints a file of tests, each of which compares an item or a field at an edge: a place that is not there,
a value of another kind, a right side that changes what the left side read. `khipu test` shows each error with its notes."""

import random
import sys

HEAD = """enum Mood {
    Good,
    Bad(any),
}

struct Thing {
    name: any,
    more: any,

    fn size(self) -> number {
        return 1
    }

    fn named(self, other: any) -> any {
        if self.name == other {
            return "same"
        }
        return self.more != other
    }
}

struct Pair {
    name: any,
    more: any,
}

fn same(x: any) -> any {
    return x
}

fn put(xs: any, x: any) -> any {
    xs[0] = x
    return x
}

fn grow(xs: any, x: any) -> any {
    push(xs, x)
    xs[0] = xs[1]
    return x
}

fn rename(r: any, x: any) -> any {
    r.name = x
    return x
}

fn drain(xs: any, x: any) -> any {
    xs.pop()
    return x
}
"""
SIMPLE = ['""', '"a"', '"b"', '"ab"', '"é"', "0", "1", "-1", "0.5", "(0 / 0)", "(1 / 0)", "true", "false", "none"]


class Edges:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.fit = ""

    def value(self, depth=2):
        r = self.r
        if not depth or r.random() < 0.55:
            return r.choice(SIMPLE)
        inner = lambda: self.value(depth - 1)
        return r.choice([
            lambda: "[" + ", ".join(inner() for _ in range(r.randint(0, 3))) + "]",
            lambda: "[" + ", ".join(r.choice(["1", "2", "(0 / 0)"]) for _ in range(r.randint(1, 3))) + "]",
            lambda: "[" + ", ".join(r.choice(["true", "false"]) for _ in range(r.randint(1, 3))) + "]",
            lambda: "range(3)",
            lambda: f"{{ name: {inner()}, more: {inner()} }}",
            lambda: f"{{ more: {inner()}, name: {inner()} }}",
            lambda: f'Json.parse("{{\\"name\\": {r.randint(0, 2)}, \\"more\\": [1]}}")',
            lambda: f"Thing {{ name: {inner()}, more: {inner()} }}",
            lambda: f"Pair {{ name: {inner()}, more: {inner()} }}",
            lambda: "Mood.Good",
            lambda: f"Mood.Bad({inner()})",
            lambda: "same",
            lambda: "Thing",
            lambda: "Mood",
            lambda: '"ab".to_bytes()',
        ])()

    def left(self, name):
        r = self.r
        item = f"{name}[{r.choice(['0', '0', '0', '1', '2', '7', '0.5', 'i', chr(34) + 'name' + chr(34), chr(34) + 'gone' + chr(34)])}]"
        field = f"{name}.{r.choice(['name', 'name', 'more', 'more', 'gone', 'size', 'Good', 'len'])}"
        if self.fit and r.random() < 0.85:
            return f"{name}{self.fit}"
        return r.choice([item, item, field, field, f"{name}?.name", name, f"{field}[0]", f"{name}[0].name", f"({field} ?? y)", f"same({name})[i]"])

    def right(self, name):
        r = self.r
        change = f"{r.choice(['put', 'grow', 'rename', 'drain'])}({name}, {r.choice(['y', self.value(0)])})"
        return r.choice(["y", "y", "y", "none", "none", r.choice(SIMPLE), r.choice(SIMPLE), change, change, self.left(name), self.left("y"), f"({self.value(1)})"])

    def test(self, name):
        op = self.r.choice(["==", "!="] if self.r.random() < 0.85 else ["<", "<=", ">", ">="])
        left, right = self.left(name), self.right(name)
        if op not in ("==", "!="):
            left, right = name + (self.fit or "[0]"), self.r.choice(["y", "y", "1", "0.5"])
        return f"{left} {op} {right}" if self.r.random() < 0.9 else f"{right} {op} {left}"

    def things(self):
        r = self.r
        x = self.value(2)
        while x in SIMPLE and r.random() < 0.8:
            x = self.value(2)
        part = r.choice([x, "same(x)"]) if r.random() < 0.3 else self.value(1)
        self.fit = ""
        first, second = self.value(1), self.value(1)
        if r.random() < 0.75:
            x, self.fit = r.choice([(f"[{first}, {second}]", "[0]"), (f"[{first}, {second}]", "[1]"), (f"{{ name: {first}, more: {second} }}", ".name"),
                                    (f"Thing {{ more: {second}, name: {first} }}", ".name"), (f"Thing {{ name: {first}, more: {second} }}", ".more"),
                                    (f"{{ name: {second}, more: {first} }}", ".more"), (f"{{ name: {first}, more: 1 }}", '["name"]')])
            part = r.choice([first, first, second, "none", part]) if self.fit != ".more" else r.choice([second, first, part])
        return x, part

    def one_place(self):
        """Things of several shapes, whose values are of one kind, read one after the other at one place in the code."""
        r = self.r
        kind = r.choice([['""', '"a"', '"b"', '"ab"'], ["0", "1", "2", "(0 / 0)"], ['"a"', "none"]])
        one = lambda: r.choice(kind)
        make = [lambda: f"{{ name: {one()}, more: {one()} }}", lambda: f"{{ more: {one()}, name: {one()} }}", lambda: f"{{ less: {one()}, name: {one()} }}",
                lambda: f"Thing {{ name: {one()}, more: {one()} }}", lambda: f"Pair {{ name: {one()}, more: {one()} }}"]
        things, read = ", ".join(r.choice(make)() for _ in range(6)), ".name"
        if r.random() < 0.4:
            things, read = ", ".join(f"[{one()}, {one()}]" for _ in range(4)), f"[{r.choice(['0', '1', '1', '0.5', '1.5', '2'])}]"
        tests = "\n".join(f"        if each{read} {r.choice(['==', '!='])} {r.choice(['y', one(), one()])} {{\n            found = found + \"{at}\"\n        }}" for at in range(3))
        return f"let each: any = none\n    let found = \"\"\n    y = {one()}\n    for thing in [{things}] {{\n        each = thing\n{tests}\n        found = found + \" \"\n    }}\n    print(found)"

    def body(self, name):
        r, test = self.r, self.test(name)
        if r.random() < 0.15:
            return self.one_place()
        return r.choice([
            f"if {test} {{\n        print(\"yes\")\n    }} else {{\n        print(\"no\")\n    }}",
            f"if {test} && {self.test(name)} {{\n        print(\"both\")\n    }}",
            f"let held = {test}\n    print(held)",
            f"let n = 0\n    while {test} && n < 3 {{\n        n = n + 1\n    }}\n    print(n)",
            f"for at in range(3) {{\n        if {test} {{\n            print(at)\n            continue\n        }}\n        {name} = y\n    }}",
            f"for each in [{name}, y, {name}] {{\n        if {self.test('each')} {{\n            print(each)\n        }}\n    }}",
            f"let show = fn() -> any {{ return {name} }}\n    if {test} {{\n        print(show())\n    }}",
            f"assert({test}, \"compared\")",
            f"let done = channel()\n    spawn(fn() {{\n        if {test} {{\n            put({name}, 1)\n        }}\n        send(done, {name})\n    }})\n    if {test} {{\n        print(1)\n    }}\n    print(receive(done), {name})",
        ])

    def program(self):
        r, parts = self.r, [HEAD]
        for at in range(r.randint(2, 4)):
            x, y = self.things()
            parts.append(f"fn made{at}(x: any, y: any) -> any\n    requires {self.test('x').replace('i]', '0]')}\n    ensures {r.choice(['result == x', 'x[0] == result', 'result != y.name', 'x.name == y'])}\n"
                         f"    example made{at}({x}, {y.replace('same(x)', '1')}) == {self.value(0)}\n{{\n    let i = 0\n    {self.body('x').replace('    y = ', '    let y = ')}\n    return {r.choice(['x', 'y', 'x[0]', 'x.name'])}\n}}\n")
        for at in range(24):
            x, y = self.things()
            if r.random() < 0.15:
                parts.append(f"test \"{at}\" {{\n    print(made{r.randint(0, 1)}({x}, {y.replace('same(x)', '1')}))\n}}\n")
            elif r.random() < 0.1:
                parts.append(f"test \"{at}\" {{\n    print(Thing {{ name: {x}, more: {y.replace('same(x)', '1')} }}.named({y.replace('same(x)', '1')}))\n}}\n")
            else:
                parts.append(f"test \"{at}\" {{\n    let i = 0\n    let x: any = {x}\n    let y: any = {y}\n    {self.body('x')}\n    print(x, y)\n}}\n")
        return "\n".join(parts)


if __name__ == "__main__":
    print(Edges(int(sys.argv[1])).program(), end="")
