import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

VALUES = ["0", "0 - 0", "0 * (0 - 1)", "1 / 0", "0 - 1 / 0", "0 / 0", "9007199254740993", "0.1", "0 - 7", "1000003", "3"]
NUMBERS, FLAGS = ["a", "b", "seed"], ["f", "g"]


def number(r, depth, names):
    if depth == 0 or r.random() < 0.25:
        return r.choice([*names, *names, r.choice(["0", "1", "2.5", "7", "0 - 3", "1000003"])])
    left, right = number(r, depth - 1, names), number(r, depth - 1, names)
    return f"({left} {r.choice(['+', '-', '*', '/', '%', '%'])} {right})"


def flag(r, depth, names):
    pick = r.random()
    if depth == 0 or pick < 0.5:
        return f"({number(r, 1, names)} {r.choice(['<', '<=', '>', '>=', '==', '!='])} {number(r, 1, names)})"
    if pick < 0.7:
        return r.choice([*FLAGS, f"!{r.choice(FLAGS)}"])
    return f"({flag(r, depth - 1, names)} {r.choice(['&&', '||'])} {flag(r, depth - 1, names)})"


def body(r, depth, names, pad):
    lines, names = [], list(names)
    for at in range(r.randint(1, 3)):
        pick = r.random()
        if pick < 0.5:
            lines.append(f"{pad}{r.choice(['a', 'b'])} = {number(r, 2, names)}")
        elif pick < 0.6:
            lines.append(f"{pad}{r.choice(FLAGS)} = {flag(r, 1, names)}")
        elif pick < 0.75:
            local = f"x{len(names)}"
            lines.append(f"{pad}let {local} = {number(r, 2, names)}")
            names.append(local)
        elif depth:
            lines += [f"{pad}if {flag(r, 1, names)} {{", *body(r, depth - 1, names, pad + "    ")]
            if r.random() < 0.5:
                lines += [f"{pad}}} else {{", *body(r, depth - 1, names, pad + "    ")]
            lines.append(f"{pad}}}")
    return lines or [f"{pad}a = a + 1"]


def program(r):
    tasks = r.randint(11, 60)
    endless = r.randint(1, 3) if r.random() < 0.25 else 0
    fails = r.choice(["", "", "", "before", "after", "both"])
    rounds = r.choice([1, 1, 1, 3])
    lengths = r.choice([[1000], [1000, 1001], [0, 1, 50, 3000], [100, 250000], [99999, 100000, 100001], [20000, 60000]])
    names = NUMBERS + (["i"] if r.random() < 0.7 else [])
    more = r.choice(["i < turns", "i < turns", "i < turns && !(f && g && a == b)", "!(i >= turns)"])
    lines = ["let results = channel()", f"let step = {r.choice(['1', '1', '0.5'])}", "", "fn work(seed: number, turns: number, first: any, second: any) {"]
    if fails == "before":
        lines += ["    if seed == 5 {", '        print("x" - seed)', "    }"]
    lines += ["    let a = first", "    let b = second", "    let f = seed % 2 == 0", "    let g = false", f"    for round in range({rounds}) {{", "        if round < 0 {", '            print("")', "        }", "        let i = 0"]
    lines += [f"        while {more} {{", *body(r, 2, names, "            "), "            i = i + step", "        }", "        b = b + round", "    }"]
    if fails in ("after", "both"):
        lines += ["    if seed == 5" + (" || seed == 6 {" if fails == "both" else " {"), "        print([1, 2][seed])", "    }"]
    lines += ['    send(results, [seed, "${a} ${1 / a} ${b} ${1 / b} ${f} ${g}"])', "}", ""]
    if r.random() < 0.15:
        lines += ["spawn(work, 0, 10, true, 1)"] if not fails else []
        mixed = not fails
    else:
        mixed = False
    for seed in range(1, tasks + 1):
        turns = "1 / 0" if seed <= endless else str(r.choice(lengths))
        lines.append(f"spawn(work, {seed}, {turns}, {r.choice(VALUES)}, {r.choice(VALUES)})")
    if mixed:
        endless = tasks
    lines += ["let seen = []", f"for _ in range({tasks + 1}) {{", '    push(seen, "")', "}", f"for _ in range({tasks - endless}) {{", "    let item = receive(results)", "    seen[item[0]] = item[1]", "}", "for item in seen {", "    print(item)", "}"]
    if mixed:
        lines.append("receive(results)")
    return "\n".join(lines) + "\n"


def on_bytecode(text):
    return re.sub(r"^( *)(while .*\{)$", r'\1\2\n\1    if false { print("") }', text, flags=re.M)


def outcome(binary, path, lines_move):
    try:
        ran = subprocess.run([binary, path], capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        return "did not end"
    errors = re.sub(r"\S*\.kp", "", ran.stderr)
    if lines_move:
        errors = re.sub(r":\d+|\d+ \||line \d+| +\|", "", errors)
    return ran.returncode, ran.stdout if ran.returncode == 0 else "", errors


def reports(run):
    if run == "did not end":
        return {run}
    return {(run[0], run[1], part.strip()) for part in re.split(r"^(?=error)", run[2], flags=re.M)[run[2] != "":]}


def alone(text):
    both = "seed == 5 || seed == 6"
    return [text.replace(both, "seed == 5"), text.replace(both, "seed == 6")] if both in text else [text]


def seen(binary, path, texts, lines_move, runs=1):
    found = set()
    for text in texts:
        path.write_text(text)
        for _ in range(runs):
            found |= reports(outcome(binary, path, lines_move))
    return found


before, after, start, count, kept = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), Path(sys.argv[5])
different, failed, late = [], 0, 0
with tempfile.TemporaryDirectory() as folder:
    path = Path(folder) / "a.kp"
    for at in range(start, start + count):
        text = program(random.Random(at))
        wanted = alone(text)
        runs = 1 if wanted == [text] else 4
        new = seen(after, path, [text], False, runs)
        moved = seen(after, path, [text], True, runs)
        failed += any(run[0] != 0 for run in new)
        late += "did not end" in new
        if not new <= seen(before, path, wanted, False) or not moved <= seen(after, path, map(on_bytecode, wanted), True):
            different.append(at)
            (kept / f"{at}.kp").write_text(text)
print(f"{count} programs, {failed} end with an error, {late} did not end, different: {different}")
