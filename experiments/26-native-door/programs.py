import os, sys

OUT, CALLS = sys.argv[1], int(sys.argv[2])
SHAPES = {
    "none": ("fn f() {\n}", "f()"),
    "constant": ("fn f() -> number {\n    return 7\n}", "last = f()"),
    "identity": ("fn f(x: number) -> number {\n    return x\n}", "last = f(i)"),
    "add": ("fn f(x: number) -> number {\n    return x + 1\n}", "last = f(i)"),
    "branch": ("fn f(x: number) -> number {\n    if x > 9 {\n        return x * 2 - 1\n    }\n    return x + 1\n}", "last = f(i)"),
    "bool": ("fn f(on: bool) -> bool {\n    return !on\n}", "last = f(true)"),
    "four": ("fn f(a: number, b: number, c: number, d: number) -> number {\n    return a + b + c + d\n}", "last = f(i, 1, 2, 3)"),
    "read": ("fn f(x: number) -> number {\n    return x + level\n}", "last = f(i)"),
    "write": ("fn f(x: number) {\n    level = x\n}", "f(i)"),
    "list": ("fn f(xs: list<number>) -> number {\n    return xs[1]\n}", "last = f(xs)"),
    "record_out": ("fn f(x: number) {\n    return { x: x }\n}", "last = f(i)"),
    "struct_out": ("fn f(x: number) -> P {\n    return P { x: x }\n}", "last = f(i)"),
    "struct": ("fn f(p: P) -> number {\n    return p.x\n}", "last = f(p)"),
}
MANY = 300


def many(turns):
    parts = [
        f"fn f{n}(x: number) -> number {{\n    if x > {n} {{\n        return x * {n + 2} - {n}\n    }}\n    return x + {n}\n}}"
        for n in range(MANY)
    ]
    parts.append("let total = 0\nfor turn in range(%d) {\n    let text = \"a\".upper()" % turns)
    parts += [f"    total = (total + f{n}(turn)) % 1000003" for n in range(MANY)]
    return "\n".join([*parts, "}", "print(total)", ""])


def door(body, call):
    return f"""struct P {{
    x: number,
}}
{body}
let level = 0
let last = none
let label = ""
let xs = [1, 2, 3]
let p = P {{ x: 4 }}
for i in range({CALLS}) {{
    label = "x"
    {call}
}}
print(last, level, label)
"""


WRITE_HEAVY = f"""let level = 0
fn above(x: number) -> number {{
    return x + level
}}
let total = 0
let label = ""
for i in range({CALLS}) {{
    level = i % 3
    label = "x"
    total = total + above(i)
}}
print(total, label)
"""

os.makedirs(OUT, exist_ok=True)
programs = {"many": many(CALLS // MANY), "write_heavy": WRITE_HEAVY}
programs |= {name: door(*shape) for name, shape in SHAPES.items()}
for name, text in programs.items():
    with open(os.path.join(OUT, name + ".kp"), "w") as file:
        file.write(text)
