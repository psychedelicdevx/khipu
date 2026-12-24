"""generated.py <programs> <first seed> <main> <new> [folder for the programs that differ]

Writes random programs full of small functions that call each other: with errors inside them, contracts, parameters
they write to, functions that are given new values, recursion up to the limit, and tasks. Every second program has only
numbers and lists of numbers in long loops, so that it becomes native code. Output, error text and exit code of both
builds have to be the same."""

import itertools
import random
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

FIELDS = ["net", "name", "count", "note"]


class Program:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.count = 0
        self.small = []
        self.text = "\n\n".join(self.parts()) + "\n"

    def fresh(self, stem):
        self.count += 1
        return f"{stem}{self.count}"

    def pick(self, *items):
        return self.r.choice(items)

    def chance(self, share):
        return self.r.random() < share

    def constant(self):
        return self.pick("0", "1", "2", "7", "0.5", '"nut"', '"a"', "none", "true") if self.chance(0.04) else self.pick("0", "1", "2", "3", "10")

    def value(self, names, depth=0):
        r = self.r
        name = r.choice(names)
        plain = [name, name, self.constant(), f"{name}.{self.pick(*FIELDS)}" if self.chance(0.03) else name, "level"]
        if depth > 1 or self.chance(0.35):
            return r.choice(plain)
        left, right = self.value(names, depth + 1), self.value(names, depth + 1)
        kind = r.random()
        if kind < 0.85:
            return f"({left} {self.pick('+', '+', '-', '*', '%')} {right})"
        if kind < 0.89:
            return f"({left} ?? {right})"
        if kind < 0.9:
            return f"[{left}, {right}]"
        if kind < 0.92:
            return f'"${{{r.choice(names)}}} and ${{{r.choice(names)}}}"'
        if kind < 0.95:
            return f"-{r.choice(names)}"
        return f"P {{ net: {left}, name: \"p\", count: 1, note: none }}.net"

    def test(self, names):
        left, right = self.r.choice(names), self.pick(self.constant(), self.r.choice(names))
        one = f"{left} {self.pick('<', '<=', '>', '>=', '==', '==', '!=')} {right}"
        if self.chance(0.2):
            return f"{one} {self.pick('&&', '||')} {self.r.choice(names)} != {self.constant()}"
        return f"!({one})" if self.chance(0.1) else one

    def contracts(self, names, returns):
        out = ""
        if self.chance(0.2):
            out += f"\n    requires {self.r.choice(names)} != {self.pick('3', '10', '1', '99')}"
        if self.chance(0.12):
            out += f"\n    ensures result != {self.pick('3', '10', '4', '99')}"
        return out + ("\n{" if out else " {")

    def body(self, names, pad="    ", depth=0):
        out, names = [], list(names)
        params = list(names)
        for _ in range(self.pick(0, 0, 1, 1, 2)):
            kind = self.r.random()
            if kind < 0.35:
                name = self.fresh("v")
                out.append(f"{pad}let {name} = {self.value(names)}")
                names.append(name)
            elif kind < 0.6 and depth < 2:
                inner = self.body(names, pad + "    ", depth + 1) if self.chance(0.7) else [f"{pad}    level = level + 1"]
                out += [f"{pad}if {self.test(names)} {{", *inner, f"{pad}}}"]
                if self.chance(0.3):
                    out[-1] += " else {"
                    out += [f"{pad}    level = {self.pick('level + 1', 'level - 1', '2')}", f"{pad}}}"]
            elif kind < 0.75:
                name = self.r.choice(params)
                out.append(f"{pad}{name} = {self.pick(name + ' + 1', self.value(names), name + ' + ' + self.r.choice(names))}")
            elif kind < 0.97:
                out.append(f"{pad}level = {self.pick('level + 1', 'level + ' + self.r.choice(names), '1')}")
            else:
                out.append(f"{pad}{self.r.choice(params)}.{self.pick('count', 'net')} = {self.value(names)}")
        if depth or self.chance(0.93):
            out.append(f"{pad}return {self.value(names)}")
        return out

    def function(self):
        name = self.fresh("small")
        kind = self.pick("numbers", "numbers", "any", "any", "item", "item")
        if kind == "item":
            text = self.item(name)
        else:
            count = self.pick(0, 1, 1, 2, 2, 3) if kind == "any" else self.pick(1, 2, 3)
            params = ["a", "b", "c"][:count]
            types = ", ".join(f"{param}: {'number' if kind == 'numbers' and self.chance(0.6) else 'any'}" for param in params)
            text = f"fn {name}({types}) -> any{self.contracts(params or ['level'], True)}\n" + "\n".join(self.body(params or ["level"])) + "\n}"
            self.small.append((name, count, False))
        return text

    def item(self, name):
        field, other = self.pick(*FIELDS), self.pick(*FIELDS)
        two = self.chance(0.6)
        body = self.pick(
            f"    return item.{field}",
            f"    return item.{field} * 1.2",
            f"    let held = item.{field}\n    item.{other} = held\n    return held",
            f"    if item.{field} != {'x' if two else '1'} {{\n        return 0\n    }}\n    item.count = item.count - 1\n    return item.net",
            f"    if item.{field} == {'x' if two else 'none'} {{\n        return item\n    }}\n    return item.{other}",
            f"    let total = 0\n    total = total + item.{field}\n    return total + {'x' if two else 'level'}",
        )
        self.small.append((name, 1 + two, True))
        return f"fn {name}(item: any{', x: any' if two else ''}) -> any{self.contracts(['item.net'], True)}\n{body}\n}}"

    def call(self, names, items):
        name, count, wants = self.r.choice(self.small)
        args = [self.pick(*names, *names, self.constant(), self.value(names)) for _ in range(count)]
        if wants:
            args[0] = self.r.choice(items) if self.chance(0.98) else args[0]
        elif self.chance(0.15):
            deeper = [small for small in self.small if small[1] == 1 and not small[2]]
            if deeper and args:
                args[self.r.randrange(len(args))] = f"{self.r.choice(deeper)[0]}({self.r.choice(names)})"
        return f"{name}({', '.join(args)})"

    def used(self, names, items, pad):
        call = self.call(names, items)
        shape = self.r.random()
        if shape < 0.3:
            return [f"{pad}print({call})"]
        if shape < 0.5:
            return [f"{pad}print([{call}, {self.call(names, items)}])"]
        if shape < 0.65:
            return [f"{pad}if {call} == {self.constant()} {{", f"{pad}    level = level + 1", f"{pad}}}"]
        if shape < 0.8:
            name = self.fresh("w")
            return [f"{pad}let {name} = {call}", f"{pad}print({name}, level)"]
        if shape < 0.9:
            return [f"{pad}print({{ one: {call}, two: {self.r.choice(names)} }}, {self.r.choice(names)} == {call})"]
        return [f'{pad}print("${{{call}}} ${{level}}")']

    def middle(self):
        name = self.fresh("mid")
        lines = []
        for _ in range(self.r.randint(1, 3)):
            lines += self.used(["a", "b"], ["item"], "    ")
        lines.append(f"    return {self.call(['a', 'b'], ['item'])}")
        self.mids.append(name)
        return f"fn {name}(item: any, a: any, b: any) -> any{self.contracts(['a', 'b'], True)}\n" + "\n".join(lines) + "\n}"

    def deep(self):
        name, call = self.fresh("deep"), self.call(["n", "n"], ["item"])
        return name, f"fn {name}(n: number, item: any) -> any {{\n    if n == 0 {{\n        return {call}\n    }}\n    let below = {name}(n - 1, item)\n    return below\n}}"

    def parts(self):
        r = self.r
        self.mids = []
        parts = ["let level = 1", "struct P {\n    net: any,\n    name: any,\n    count: any,\n    note: any,\n}"]
        parts += [self.function() for _ in range(r.randint(2, 5))]
        parts += [self.middle() for _ in range(r.randint(1, 3))]
        name, text = self.deep()
        parts.append(text)
        rows = []
        for at in range(r.randint(2, 4)):
            cells = f"net: {self.pick(at, 1.5, 3)}, name: {self.pick(chr(34) + 'nut' + chr(34), chr(34) + 'a' + chr(34))}, count: {at}, note: {self.pick('none', '1')}"
            rows.append(self.pick(f"{{ {cells} }}", f"P {{ {cells} }}"))
        if self.chance(0.15):
            rows.append(self.pick("4", '"text"', "none", "{ net: 1 }"))
        parts.append("let items: list<any> = [" + ", ".join(rows) + "]")
        for _ in range(r.randint(2, 5)):
            kind = r.random()
            if kind < 0.55:
                inner = []
                for _ in range(r.randint(1, 3)):
                    inner += self.used(["i", "i", "level"], ["item"], "        ")
                if self.chance(0.6):
                    inner.append(f"        print({r.choice(self.mids)}(item, i, {self.pick('i', 'level', '2')}))")
                if self.chance(0.2):
                    inner.insert(r.randrange(len(inner) + 1), f"        if i == 2 {{\n            {self.given(8)}\n        }}")
                parts.append(f"for i in range({self.pick(1, 3, 3, 40)}) {{\n    for item in items {{\n" + "\n".join(inner) + "\n    }\n}")
            elif kind < 0.7:
                parts.append(f"print({name}({self.pick(5, 9000, 9994, 9995, 9996, 9997, 9998, 9999, 12000)}, items[0]))")
            elif kind < 0.85:
                done = self.fresh("done")
                parts.append(f"let {done} = channel()\nspawn(fn() {{\n    for i in range(3) {{\n        send({done}, {r.choice(self.mids)}(items[0], i, 2))\n    }}\n}})\nprint(receive({done}), receive({done}), receive({done}))")
            else:
                parts.append(self.given(0))
        parts.append("print(level, items)")
        return parts

    def given(self, _):
        name, count, wants = self.r.choice(self.small)
        others = [other for other, args, _ in self.small if args == count and other != name]
        params = ", ".join(f"{param}: any" for param in ["a", "b", "c"][:count])
        fresh = f"fn({params}) -> any {{ return {self.constant()} }}"
        return f"{name} = {self.pick(*others, fresh)}"


class Numbers:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.calls = []
        self.lists, self.most = self.r.random() < 0.25, self.r.choice([0, 0, 1, 2])
        parts = ["let level = 1", "let other = 0.5", "let kept = [3, 1, 4, 1, 5, 9, 2, 6]"]
        parts += [self.function(at) for at in range(self.r.randint(2, 6))]
        parts += [self.loop(at) for at in range(self.r.randint(1, 3))]
        if self.r.random() < 0.4:
            parts.append(self.deep())
        self.text = "\n\n".join([*parts, "print(level, other, kept)"]) + "\n"

    def value(self, names, depth=0):
        r = self.r
        if depth > self.most or r.random() < 0.3:
            return r.choice([*names, *names, "level", "other", "2", "0.25", "7"])
        kind = r.random()
        if kind > 0.9:
            return f"({self.value(names, depth + 1)} % {r.choice(['7', '0.75', 'a', 'level'] if 'a' in names else ['7', '0.75'])})"
        if kind < 0.3 and self.calls:
            name, count = r.choice(self.calls)
            return f"{name}({', '.join(self.value(names, depth + 1) for _ in range(count))})"
        if kind < 0.38 and self.lists:
            return f"kept[{r.choice(names)} % 8]" if r.random() < 0.8 else f"kept[{r.choice(names)}]"
        return f"({self.value(names, depth + 1)} {r.choice('++-*')} {self.value(names, depth + 1)})"

    def body(self, names, pad):
        r, out, own = self.r, [], list(names)
        for _ in range(r.choice([0, 0, 1, 1, 2, 3])):
            kind = r.random()
            if kind < 0.3:
                out.append(f"{pad}let v{len(own)} = {self.value(own)}")
                own.append(f"v{len(own)}")
            elif kind < 0.5:
                out.append(f"{pad}{r.choice(['level', 'other'])} = {self.value(own)} % {r.choice([97, 1009, 3.5])}")
            elif kind < 0.6:
                out.append(f"{pad}{r.choice(own)} = {self.value(own)}")
            elif kind < 0.7 and self.lists:
                out.append(f"{pad}kept[{r.choice([0, 3, 7, 7, 9])}] = {self.value(own)} % 11")
            else:
                leave = f"return {self.value(own)}"
                out += [f"{pad}if {r.choice(own)} {r.choice(['<', '>', '==', '!='])} {self.value(own)} {{", f"{pad}    {leave}", f"{pad}}}"]
        return [*out, f"{pad}return {self.value(own)}"]

    def function(self, at):
        r, name, count = self.r, f"f{at}", self.r.randint(1, 3)
        names = ["a", "b", "c"][:count]
        head = f"fn {name}({', '.join(name + ': number' for name in names)}) -> number"
        if r.random() < 0.2:
            head += f"\n    requires a != {r.choice([3, 700, 2999, 100000])}\n"
        lines = self.body(names, "    ")
        if r.random() < 0.15:
            less = ", ".join(["a - 1", *names[1:]])
            lines = [f"    if a > {r.choice([0, 0, 0, -8000, -20000])} {{", f"        return {name}({less}) {r.choice(['', '+ 1'])}", "    }", *lines]
        self.calls.append((name, count))
        return head + " {\n" + "\n".join(lines) + "\n}"

    def deep(self):
        name, count = self.r.choice(self.calls)
        call = f"{name}({', '.join(['n'] * count)})"
        turns = self.r.randint(9990, 10001)
        return f"fn deep(n: number) -> number {{\n    if n < 1 {{\n        return {call}\n    }}\n    return deep(n - 1)\n}}\n\nfor i in range(3000) {{\n    deep(i % 3)\n}}\nprint(deep({turns}))"

    def loop(self, at):
        r = self.r
        turns = r.choice([5, 1500, 3000, 3000])
        lines = [f"        sum = (sum + {self.value(['i', 'i', 'sum'])}) % 100003" for _ in range(r.randint(1, 2))]
        if r.random() < 0.25:
            lines.append(f"        level = {self.value(['i', 'sum'])} % 13")
        same = [pair for pair in itertools.permutations(self.calls, 2) if pair[0][1] == pair[1][1]]
        given = ""
        if same and r.random() < 0.3:
            (one, _), (two, _) = r.choice(same)
            given = f"\n{one} = {two}"
        whole = f"    let sum = 0\n    for i in range({turns}) {{\n" + "\n".join(lines) + "\n    }"
        if r.random() < 0.5:
            return f"fn run{at}() -> number {{\n{whole}\n    return sum\n}}\n\nprint(run{at}()){given}\nprint(run{at}())"
        done = f"done{at}"
        if r.random() < 0.3:
            return f"let {done} = channel()\nspawn(fn() {{\n{whole}\n    send({done}, sum)\n}})\nprint(receive({done})){given}"
        return f"if true {{\n{whole}\n    print(sum)\n}}{given}"


def run(build, path):
    try:
        done = subprocess.run([build, path], capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        return "too long", "", 0
    return done.stdout, done.stderr, done.returncode


def main():
    count, first, old, new = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3], sys.argv[4]
    keep = Path(sys.argv[5]) if len(sys.argv) > 5 else None
    folder, seen, wrong = Path(tempfile.mkdtemp()), Counter(), 0

    def one(seed):
        path = folder / f"{seed}.kp"
        path.write_text((Numbers if seed % 2 else Program)(seed).text)
        return seed, path, run(old, path), run(new, path)

    with ThreadPoolExecutor(3) as pool:
        for seed, path, before, after in pool.map(one, range(first, first + count)):
            said = before[1].split("\n")[0]
            seen["ran to its end" if before[2] == 0 else said.split(":")[0]] += 1
            seen["called on line"] += "called on line" in before[1]
            seen["printed something first"] += bool(before[0]) and before[2] != 0
            if before != after:
                wrong += 1
                print("DIFFERENT", seed, flush=True)
                if keep:
                    keep.mkdir(exist_ok=True)
                    (keep / path.name).write_text(path.read_text())
            path.unlink()
    print(count, "programs,", wrong, "different;", dict(seen))


if __name__ == "__main__":
    main()
