import json
import random
import re

from pairs import HERE

WORDS = [chr(c) for c in range(97, 123)]
EVERYTHING = [chr(c) for c in range(1, 127)] + list("éßñ€日😀\u00a0\u0085") + list("\"\\=&%#?/:;,+$ \n\r\t") * 2


class Values:
    def __init__(self, text, seed):
        self.random = random.Random(seed)
        self.text = text
        self.plain = False
        self.structs, self.enums = {}, {}
        for kind, name, body in re.findall(r"^(struct|enum) (\w+) \{\n(.*?)^\}", text, re.S | re.M):
            lines = [line.strip().rstrip(",") for line in body.strip().split("\n")]
            if kind == "struct":
                self.structs[name] = [line.split(": ", 1) for line in lines]
            else:
                self.enums[name] = [(l.split("(")[0], l[l.index("(") + 1:-1] if "(" in l else None) for l in lines]
        self.known = [w for w in re.findall(r'"((?:[^"\\$]|\\[nt"\\])+)"', text) if len(w) < 12]

    def number(self):
        r = self.random
        size = r.choice([1, 2, 8, 16, 31, 38])
        n = r.getrandbits(size)
        if not self.plain:
            n = r.choice([n, n, -n, n / 4, 0])
        return n

    def string(self):
        r = self.random
        if self.plain:
            return "".join(r.choice(WORDS) for _ in range(r.randint(1, 6)))
        if r.random() < 0.1 and self.known:
            return json.loads('"' + r.choice(self.known) + '"')
        return "".join(r.choice(EVERYTHING) for _ in range(r.randint(0, 6)))

    def make(self, ty, depth=0):
        r = self.random
        if ty.endswith("?"):
            return "none" if r.random() < 0.3 else self.make(ty[:-1], depth)
        if ty == "number":
            return repr(self.number())
        if ty == "string":
            return quoted(self.string())
        if ty == "bool":
            return r.choice(["true", "false"])
        if ty == "bytes":
            return "bytes([" + ", ".join(str(r.getrandbits(8)) for _ in range(r.randint(0, 9))) + "])"
        if ty.startswith("list<"):
            return "[" + ", ".join(self.make(ty[5:-1], depth + 1) for _ in range(r.randint(0, max(0, 4 - depth)))) + "]"
        if ty in self.structs:
            return f"{ty} {{ " + ", ".join(f"{f}: {self.make(t, depth + 1)}" for f, t in self.structs[ty]) + " }"
        name, payload = r.choice(self.enums[ty])
        return f"{ty}.{name}" + (f"({self.make(payload, depth + 1)})" if payload else "")


def quoted(text):
    out = ""
    for c in text:
        if c in '"\\$':
            out += "\\" + c
        elif c == "\n":
            out += "\\n"
        elif c == "\t":
            out += "\\t"
        else:
            out += c
    return f'"{out}"'


def change(text, r):
    at = r.randint(0, len(text))
    letter = r.choice([r.choice(EVERYTHING), r.choice(text) if text else "a", r.choice("0123456789abcdefABCDEF=")])
    how = r.randrange(4)
    if how == 0:
        return text[:at] + text[at + 1:]
    if how == 1:
        return text[:at] + letter + text[at:]
    if how == 2:
        other = r.randint(0, len(text))
        return text[:min(at, other)] + text[max(at, other):]
    return text[:at] + letter + text[at + 1:]


def values_program(pair, amount, seed):
    values = Values(pair.source, seed)
    made = []
    for i in range(amount):
        values.plain = i % 2 == 0
        made.append(values.make(pair.type))
    return made


def listed(name, ty, items):
    out = [f"let {name}: list<{ty}> = []"]
    for i in range(0, len(items), 50):
        out.append(f"for item in [{', '.join(items[i:i + 50])}] {{\n    push({name}, item)\n}}")
    return "\n".join(out) + "\n"


def keeps_requires(pair, made):
    test = " && ".join(f"({clause[len('requires '):]})" for clause in pair.requires) or "true"
    return (
        pair.source
        + f"\nfn allowed({pair.param}: {pair.type}) -> bool {{\n    return {test}\n}}\n"
        + listed("values_", pair.type, made)
        + "for item in values_ {\n    print(allowed(item))\n}\n"
    )


def writes(pair, text, made):
    return text + "\n" + listed("values_", pair.type, made) + (
        f"for item in values_ {{\n    print(Json.stringify({pair.write}(item)))\n}}\n"
    )


SHOWN = """
fn numbers_in(data: bytes?) -> list<number> {
    let found: list<number> = []
    for i in range((data ?? bytes([])).len()) {
        push(found, (data ?? bytes([]))[i])
    }
    return found
}
"""


def reads(pair, text, texts):
    fields = re.search(rf"^struct {pair.type} \{{\n(.*?)^\}}", text, re.S | re.M) if pair.type != "bytes" else None
    shown = "back"
    if pair.type == "bytes":
        shown += ", numbers_in(back)"
    elif fields:
        shown += "".join(f", numbers_in(back?.{name})" for name in re.findall(r"(\w+): bytes", fields.group(1)))
    return text + "\n" + SHOWN + listed("texts_", "string", [quoted(t) for t in texts]) + (
        f"for item in texts_ {{\n    let back = {pair.read}(item)\n    print([{shown}])\n}}\n"
    )
