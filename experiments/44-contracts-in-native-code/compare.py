"""compare.py <programs> <first seed> <main> <new> [folder for the programs that differ]

Writes random programs full of contracts and runs each three ways: with `main`, with the new
build, and with the new build when a line in every function and loop keeps it on the bytecode.
Output, error text and exit code have to be the same."""

import random
import re
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

KEEP = "if false { print(0) }"
LIMITS = [3, 40, 700, 1030, 1200, 2000, *[10**9] * 8]


class Program:
    def __init__(self, seed):
        self.random = random.Random(seed)
        self.functions = []
        self.names = 0
        self.text = "\n".join(self.lines())

    def pick(self, *items):
        return self.random.choice(items)

    def chance(self, share):
        return self.random.random() < share

    def name(self, start):
        self.names += 1
        return f"{start}{self.names}"

    def number(self, scope, depth=0):
        leaves = [*scope["numbers"], str(self.random.randint(0, 9)), "g"]
        if scope["list"]:
            leaves += [f"len({scope['list']})", f"{scope['list']}[{self.random.randint(0, 2)}]"]
        if scope["struct"]:
            leaves += [f"{scope['struct']}.x", f"{scope['struct']}.y"]
        if depth > 1 or self.chance(0.4):
            return self.random.choice(leaves)
        left, right = self.number(scope, depth + 1), self.number(scope, depth + 1)
        if self.chance(0.2):
            right = self.pick("3", "10", right)
            return f"({left} {self.pick('%', '/')} {right})"
        return f"({left} {self.pick('+', '-', '*')} {right})"

    def condition(self, scope):
        kinds = ["compare", "compare", "compare", "both", "not"]
        kind = self.random.choice(kinds)
        if kind == "both":
            return f"{self.condition(scope)} {self.pick('&&', '||')} {self.condition(scope)}"
        if kind == "not":
            return f"!({self.condition(scope)})"
        return f"{self.number(scope)} {self.pick('<', '<=', '>', '>=', '==', '!=')} {self.number(scope)}"

    def limit(self, scope):
        limit = self.random.choice(LIMITS)
        what = [f"a < {limit}", f"a != {limit}", f"g < {limit}", f"a + b <= {limit}", f"near(a, {limit})"]
        if scope["list"]:
            what += [f"len({scope['list']}) < {limit}", f"{scope['list']}[0] < {limit}", f"b < len({scope['list']})"]
            what += [f"{scope['list']}.len() < {limit}", f"rising({scope['list']})"]
        if scope["struct"]:
            what.append(f"{scope['struct']}.x < {limit}")
        if self.chance(0.04):
            return self.condition(scope)
        return self.random.choice(what)

    def promise(self, scope, returns):
        limit = self.random.choice(LIMITS)
        what = {
            "number": [f"result < {limit}", f"result != {limit}", "result == result", f"result <= {limit} || a < {limit}"],
            "bool": [f"result || a < {limit}", "result == result", f"!result || a != {limit}"],
            "P": [f"result.x < {limit}", "result.x == a"],
            "none": [f"g < {limit}"],
        }[returns]
        return self.limit(scope) if self.chance(0.3) else self.random.choice(what)

    def call(self, function, a, b, target_list, struct):
        args = [a, b]
        if function["list"]:
            args.append(target_list)
        if function["struct"]:
            args.append(struct)
        return f"{function['name']}({', '.join(args)})"

    def usable(self, scope):
        return [f for f in self.functions if (scope["list"] or not f["list"]) and (scope["struct"] or not f["struct"])]

    def statements(self, scope, indent, function, depth=0):
        pad = " " * indent
        out = []
        for _ in range(self.random.randint(0, 3)):
            kind = self.pick("let", "if", "global", "write", "push", "loop", "call", "call", "struct", "recurse")
            if kind == "let":
                name = self.name("t")
                out.append(f"{pad}let {name} = {self.number(scope)}")
                scope["numbers"].append(name)
            elif kind == "if" and depth < 2:
                inner = dict(scope, numbers=list(scope["numbers"]))
                out.append(f"{pad}if {self.condition(scope)} {{")
                out += self.statements(inner, indent + 4, function, depth + 1)
                if self.chance(0.4):
                    out += self.returned(inner, indent + 4, function)
                out.append(f"{pad}}}")
            elif kind == "global":
                out.append(f"{pad}g = g + {self.pick('1', '1', 'b', 'a % 3')}")
            elif kind == "write" and scope["list"] and self.chance(0.6):
                at = self.pick("0", "1", "2", "b", "a % 3")
                out.append(f"{pad}{scope['list']}[{at}] = {self.number(scope)}")
            elif kind == "push" and scope["list"] and self.chance(0.4):
                out.append(f"{pad}push({scope['list']}, {self.number(scope)})")
            elif kind == "loop" and depth < 2:
                name, total = self.name("j"), self.name("t")
                out.append(f"{pad}let {total} = 0")
                out.append(f"{pad}for {name} in range({self.pick('2', '3', 'b')}) {{ KEEP")
                inner = dict(scope, numbers=[*scope["numbers"], name])
                out += self.statements(inner, indent + 4, function, depth + 1)
                out.append(f"{pad}    {total} = {total} + {self.number(inner)}")
                out.append(f"{pad}}}")
                scope["numbers"].append(total)
            elif kind == "call" and self.usable(scope):
                callee = self.random.choice(self.usable(scope))
                call = self.call(callee, self.pick("a", "b", self.number(scope)), "b", scope["list"], scope["struct"])
                if callee["returns"] == "number":
                    name = self.name("t")
                    out.append(f"{pad}let {name} = {call}")
                    scope["numbers"].append(name)
                elif callee["returns"] == "bool":
                    out.append(f"{pad}if {call} {{")
                    out.append(f"{pad}    g = g + 1")
                    out.append(f"{pad}}}")
                elif callee["returns"] == "none":
                    out.append(f"{pad}{call}")
                else:
                    name = self.name("p")
                    out.append(f"{pad}let {name} = {call}")
                    scope["numbers"].append(f"{name}.x")
            elif kind == "struct":
                name = self.name("p")
                out.append(f"{pad}let {name} = P {{ x: {self.number(scope)}, y: {self.number(scope)} }}")
                if self.chance(0.5):
                    out.append(f"{pad}{name}.x = {self.number(scope)}")
                scope["numbers"].append(f"{name}.x")
            elif kind == "recurse" and function["returns"] == "number" and not scope["list"]:
                call = self.call(function, "a", "b - 1", None, scope["struct"])
                out.append(f"{pad}if b > 0 {{")
                out.append(f"{pad}    return {call} + {self.pick('1', 'a', 'b')}")
                out.append(f"{pad}}}")
        return out

    def returned(self, scope, indent, function):
        value = {
            "number": lambda: self.pick("a", self.number(scope)),
            "bool": lambda: self.condition(scope),
            "P": lambda: f"P {{ x: {self.pick('a', self.number(scope))}, y: {self.number(scope)} }}",
            "none": lambda: "",
        }[function["returns"]]()
        return [f"{' ' * indent}return {value}".rstrip()]

    def function(self):
        function = {
            "name": self.name("f"),
            "list": self.chance(0.35),
            "struct": self.chance(0.2),
            "returns": self.pick("number", "number", "number", "bool", "P", "none"),
        }
        scope = {
            "numbers": ["a", "b"],
            "list": "xs" if function["list"] else None,
            "struct": "p" if function["struct"] else None,
        }
        typed = self.chance(0.8)
        params = ["a: number", "b: number"] if typed else ["a", "b"]
        if function["list"]:
            params.append("xs: list<number>")
        if function["struct"]:
            params.append("p: P")
        shown = "" if function["returns"] == "none" or not typed else f" -> {function['returns']}"
        out = [f"fn {function['name']}({', '.join(params)}){shown}"]
        out += [f"    requires {self.limit(scope)}" for _ in range(self.pick(0, 1, 1, 2))]
        out += [f"    ensures {self.promise(scope, function['returns'])}" for _ in range(self.pick(0, 0, 1, 1, 2))]
        if len(out) == 1:
            out[0] += " { KEEP"
        else:
            out.append("{ KEEP")
        out += self.statements(scope, 4, function)
        if function["returns"] != "none":
            out += self.returned(scope, 4, function)
        out.append("}")
        self.functions.append(function)
        return out

    def turn(self, indent, target):
        pad = " " * indent
        function = self.random.choice(self.functions)
        call = self.call(function, self.pick("i", "i", "i % 50", "total % 9"), self.pick("i % 4", "2", "i % 3"), target, "p")
        out = []
        if function["struct"]:
            out.append(f"{pad}let p = P {{ x: i, y: 1 }}")
        if function["returns"] == "number":
            if self.chance(0.2):
                out.append(f"{pad}{target}[i % 3] = {call}")
            else:
                out.append(f"{pad}total = total + {call}")
        elif function["returns"] == "bool":
            out += [f"{pad}if {call} {{", f"{pad}    total = total + 1", f"{pad}}}"]
        elif function["returns"] == "none":
            out.append(f"{pad}{call}")
        else:
            out += [f"{pad}let r = {call}", f"{pad}total = total + r.x"]
        if self.chance(0.15):
            out.append(f"{pad}push({target}, i)")
        return out

    def loop(self, indent, rounds, target):
        pad = " " * indent
        out = [f"{pad}let total = 0"]
        interpreted = [f"{pad}    if i % 1000 == 999 {{", f"{pad}        print(\"at\", i)", f"{pad}    }}"]
        body = self.turn(indent + 4, target) + (interpreted if self.chance(0.35) else [])
        if self.chance(0.7):
            out += [f"{pad}for i in range({rounds}) {{ KEEP", *body, f"{pad}}}"]
        else:
            out += [f"{pad}let i = 0", f"{pad}while i < {rounds} {{ KEEP", *body, f"{pad}    i = i + 1", f"{pad}}}"]
        return out

    def lines(self):
        out = ["struct P {", "    x: number,", "    y: number,", "}", "let g = 0"]
        out += ["let numbers = [1, 2, 3, 4]", "let out = channel()"]
        out += ["fn near(a: number, limit: number) -> bool { KEEP", "    return a < limit", "}"]
        out += ["fn rising(xs: list<number>) -> bool { KEEP", "    return xs[0] <= xs[1]", "}"]
        for _ in range(self.random.randint(1, 4)):
            out += self.function()
        for part in range(self.random.randint(1, 3)):
            rounds = self.pick(5, 60, 1100, 1300, 2500)
            place = self.pick("top", "top", "function", "task")
            if place == "top":
                out += ["if true {", *self.loop(4, rounds, "numbers"), "    print(total, g)", "}"]
            elif place == "function":
                out += [f"fn run{part}(numbers: list<number>, n: number) -> number {{ KEEP"]
                out += [*self.loop(4, "n", "numbers"), "    return total", "}"]
                out.append(f"print(run{part}(numbers, {rounds}), g)")
            else:
                out += [f"fn job{part}(n: number) {{ KEEP", "    let mine = [1, 2, 3]"]
                out += [*self.loop(4, "n", "mine"), "    send(out, [total, g, len(mine), mine[0]])", "}"]
                out += [f"spawn(job{part}, {rounds})", "print(receive(out))"]
        out += ["print(g, len(numbers), numbers[0], numbers[1], numbers[2])", ""]
        return out


def run(binary, path):
    try:
        done = subprocess.run([binary, str(path)], capture_output=True, text=True, timeout=20)
    except subprocess.TimeoutExpired:
        return "slow", "", ""
    clean = [re.sub(r"\s+$", "", re.sub(r"\^+", "^", part.replace(KEEP, "")), flags=re.M) for part in (done.stdout, done.stderr)]
    return done.returncode, *clean


def without_notes(result):
    code, out, error = result
    return code, out, [line for line in error.splitlines() if not line.startswith("  = ")]


def main():
    count, first = int(sys.argv[1]), int(sys.argv[2])
    old, new = sys.argv[3:5]
    seen = Counter()
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "main.kp"
        for seed in range(first, first + count):
            text = Program(seed).text
            plain, kept = text.replace("KEEP", ""), text.replace("KEEP", KEEP)
            path.write_text(plain)
            before, after = run(old, path), run(new, path)
            path.write_text(kept)
            bytecode = run(new, path)
            code = re.search(r"error\[(K\d+)\]", after[2])
            seen[code[1] if code else "ran to its end" if after[0] == 0 else str(after[0])] += 1
            if before == after == bytecode:
                continue
            notes = without_notes(before) == without_notes(after) == without_notes(bytecode)
            if notes and code and code[1] == "K401":
                seen["index error with fewer notes, " + ("new" if before == bytecode else "as before")] += 1
                continue
            seen["DIFFERENT"] += 1
            print(f"seed {seed} differs", flush=True)
            if len(sys.argv) > 5:
                Path(sys.argv[5], f"{seed}.kp").write_text(plain)
    for what, times in seen.most_common():
        print(f"{times:6} {what}")


if __name__ == "__main__":
    main()
