"""generate.py <file> <documents> <seed>

Writes that many JSON documents to the file, with a NUL between them. About a third are
broken in one or two places, and some have names given twice, numbers that do not fit and
escapes that mean nothing."""

import json
import random
import sys

NAMES = ["id", "name", "tags", "a", "b", "", "A", "é", "\\u0061", "x\\ny", "\\\\u0061", "\\ud83d\\ude00"]
PIECES = ["a", "word ", "é", "織", "🧶", "\\n", '\\"', "\\\\", "\\/", "\\b\\f\\r\\t", "\\u00e9", "\\uD83E\\uDDF6", "\x7f"]
WRONG = ["\\ud83d", "\\ude00", "\\ud83dx", "\\ud83d\\n", "\\u12", "\\q", "\n", "\x01"]
NUMBERS = ["0", "-0", "0.0", "-0.0", "1e15", "1E+2", "9e15", "1e-5", "1e22", "1e23", "4.35", "0.1", "1e-999", "9007199254740993", "18446744073709551615", "18446744073709551616", "-9223372036854775808", "-9223372036854775809", "2.2250738585072011e-308", "1.7976931348623157e308"]
WRONG_NUMBERS = ["01", "-01", "1.", ".5", "+1", "1e", "1e+", "-", "1e999", "-1e999", "1.7976931348623159e308", "0x10", "1_000", "1-2", "NaN", "Infinity", "None"]
TOKENS = list('{}[],:"\\0-.etn \n\x01é') + ["null", '""', "[]", "{}", "//", "/**/", "\ufeff", "'"]


def blank(rng):
    return rng.choice([" ", "\n", "\t", "\r\n", "  "]) if rng.random() < 0.15 else ""


def number(rng):
    kind = rng.random()
    if kind < 0.02:
        return rng.choice(WRONG_NUMBERS)
    if kind < 0.3:
        return rng.choice(NUMBERS)
    if kind < 0.6:
        return str(rng.randrange(-(10 ** rng.randrange(1, 25)), 10 ** rng.randrange(1, 25)))
    if kind < 0.8:
        return repr(rng.uniform(-1, 1) * 10 ** rng.randrange(-300, 300))
    digits = "".join(rng.choice("0123456789") for _ in range(rng.randrange(1, 30)))
    return f"{rng.randrange(1000)}.{digits}" + rng.choice(["", "", f"e{rng.randrange(-330, 300)}"])


def string(rng, pieces):
    text = "".join(rng.choice(pieces) for _ in range(rng.randrange(5)))
    if rng.random() < 0.01:
        text += rng.choice(WRONG)
    return f'"{text}"'


def document(rng, depth):
    kind = rng.random()
    if depth == 0 or kind < 0.35:
        text = rng.choice([lambda: rng.choice(["null", "true", "false"]), lambda: number(rng), lambda: string(rng, PIECES)])()
    elif kind < 0.65:
        items = [document(rng, rng.choice([0, depth - 1])) for _ in range(rng.randrange(6))]
        if rng.random() < 0.3:
            items = [number(rng) for _ in items]
        text = "[" + blank(rng) + ",".join(items) + "]"
    else:
        names = rng.sample(NAMES, rng.randrange(6))
        if names and rng.random() < 0.1:
            names.append(rng.choice(names))
        rows = [names] * rng.choice([1, 1, 3])
        rows = [",".join(f'{blank(rng)}"{name}"{blank(rng)}:{document(rng, depth - 1 if len(rows) == 1 else 0)}' for name in row) for row in rows]
        rows = ["{" + row + "}" for row in rows]
        text = rows[0] if len(rows) == 1 else "[" + ",".join(rows) + "]"
    return blank(rng) + text + blank(rng)


def broken(rng, text):
    for _ in range(rng.randrange(1, 3)):
        at = rng.randrange(len(text) + 1)
        text = rng.choice([
            lambda: text[:at],
            lambda: text[:at] + text[at + 1:],
            lambda: text[:at] + rng.choice(TOKENS) + text[at:],
            lambda: text[:at] + rng.choice(TOKENS) + text[at + 1:],
        ])()
    return text


def deep(rng):
    levels = rng.randrange(120, 135)
    opened = [rng.choice([("[", "]"), ('{"a":', "}")]) for _ in range(levels)]
    return "".join(a for a, _ in opened) + "1" + "".join(b for _, b in reversed(opened))


rng = random.Random(int(sys.argv[3]))
documents = []
for _ in range(int(sys.argv[2])):
    text = deep(rng) if rng.random() < 0.01 else document(rng, rng.randrange(6))
    documents.append(broken(rng, text) if rng.random() < 0.33 else text)
with open(sys.argv[1], "w", newline="") as out:
    out.write("\0".join(documents))
