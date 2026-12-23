import collections, os, random, re, subprocess, sys, tempfile

OLD, NEW = map(os.path.abspath, sys.argv[1:3])
COUNT, SEED = int(sys.argv[3]), int(sys.argv[4])
GUARD = ' if false { print("") }'
NUMBERS = ["0", "1", "2", "-1", "0.5", "3", "7", "-0", "-0.0", "0 / 0", "1 / 0", "-1 / 0", "9007199254740993", "1000000", "i", "i % 5", "-i"]
OTHERS = ["none", '"a"', "true", "[1]", "{ a: 1 }"]


def number(r, names, depth=0):
    pick = r.random()
    if depth > 2 or pick < 0.4:
        return r.choice(names + ["0", "1", "2", "0.5", "-1"])
    if pick < 0.9:
        return f"({number(r, names, depth + 1)} {r.choice('+-*/%')} {number(r, names, depth + 1)})"
    return f"-({number(r, names, depth + 1)})"


def test(r, names, flags):
    pick = r.random()
    if flags and pick < 0.4:
        return r.choice(["", "!"]) + r.choice(flags)
    if pick < 0.8:
        return f"{number(r, names, 2)} {r.choice(['<', '<=', '>', '>=', '==', '!='])} {number(r, names, 1)}"
    return f"{test(r, names, flags)} {r.choice(['&&', '||'])} {test(r, names, flags)}"


def function(r, at, earlier):
    kinds = [r.choice(["number", "number", "number", "bool", "list", "struct"]) for _ in range(r.randint(0, 4))]
    if r.random() < 0.5:
        kinds = [kind if kind in ("number", "bool") else "number" for kind in kinds]
    typed = r.random() < 0.6
    spelled = {"number": "number", "bool": "bool", "list": "list<number>", "struct": "P"}
    names = [f"p{n}" for n, kind in enumerate(kinds) if kind == "number"]
    flags = [f"p{n}" for n, kind in enumerate(kinds) if kind == "bool"]
    lists = [f"p{n}" for n, kind in enumerate(kinds) if kind == "list"]
    names += [f"p{n}.x" for n, kind in enumerate(kinds) if kind == "struct"]
    flags += [f"p{n}.on" for n, kind in enumerate(kinds) if kind == "struct"]
    params = ", ".join(f"p{n}" + (f": {spelled[kind]}" if typed or kind in ("list", "struct") else "") for n, kind in enumerate(kinds))
    if r.random() < 0.4:
        names += ["g", "h"]
    if r.random() < 0.2:
        flags += ["on"]
    returns = r.choice(["number", "number", "number", "bool", "nothing"])
    body = []
    if r.random() < 0.25:
        body.append(f"    {r.choice(['g', 'h'])} = {number(r, names or ['1'])}")
    if r.random() < 0.1:
        body.append(f"    on = {test(r, names, flags)}")
    if lists and r.random() < 0.4:
        body.append(f"    {lists[0]}[0] = {number(r, names)}")
    if lists and r.random() < 0.2:
        body.append(f"    push({lists[0]}, {number(r, names)})")
    if lists:
        body.append(f"    let item = {lists[0]}[{r.choice(['0', '1', '2', '5', '0.5', number(r, names, 2)])}]")
        names = names + ["item"]
    if r.random() < 0.15:
        body.append(f"    let sum = 0\n    for k in range({r.choice(['3', '0', '2.5', number(r, names, 2)])} % 9) {{\n        sum = sum + k\n    }}")
        names = names + ["sum"]
    callable_ = [f for f in earlier if f["returns"] == "number"]
    if callable_ and r.random() < 0.3:
        other = r.choice(callable_)
        if all(kind == "number" for kind in other["kinds"]):
            args = ", ".join(number(r, names, 2) for _ in other["kinds"])
            body.append(f"    let called = f{other['at']}({args})")
            names = names + ["called"]
    recursive = typed and returns == "number" and kinds[:1] == ["number"] and r.random() < 0.35
    if recursive:
        step = r.choice(["p0 - 1", "p0 - 1", "p0 - 1", "p0 / 2", "p0 + 1"])
        rest = "".join(f", p{n}" for n in range(1, len(kinds)))
        body.append(f"    if p0 {r.choice(['>', '!='])} 0 {{\n        return {r.choice(['1 + ', '', 'p0 * '])}f{at}({step}{rest})\n    }}")
    value = {"number": lambda: number(r, names), "bool": lambda: test(r, names, flags)}.get(returns)
    if value and r.random() < 0.5:
        body.append(f"    if {test(r, names, flags)} {{\n        return {value()}\n    }}")
    if value:
        body.append(f"    return {value()}")
    result = f" -> {returns}" if typed and value else ""
    text = f"fn f{at}({params}){result} {{@\n" + "\n".join(body) + "\n}"
    return {"at": at, "kinds": kinds, "returns": returns, "text": text, "typed": typed}


def call(r, f, wild):
    args = []
    for kind in f["kinds"]:
        if wild and not f["typed"] and r.random() < 0.3:
            args.append(r.choice(OTHERS))
        elif kind == "number":
            args.append(r.choice(NUMBERS))
        elif kind == "bool":
            args.append(r.choice(["true", "false", "i % 2 == 0"]))
        else:
            args.append(r.choice(["xs", "xs", "ys"]) if kind == "list" else r.choice(["p", "q"]))
    return f"f{f['at']}({', '.join(args)})"


def program(seed):
    r = random.Random(seed)
    functions = []
    for at in range(r.randint(1, 4)):
        functions.append(function(r, at, functions))
    lines = ["struct P {\n    x: number,\n    on: bool,\n}", "let g = 1", "let h = -0.0", "let on = false", "let xs = [1, 2, 3]", "let ys = [-0.0, 0 / 0, 4]", "let p = P { x: 2, on: true }", "let q = P { x: -1, on: false }", "let shown = none"]
    lines += [f["text"] for f in functions]
    turns = r.choice([1030, 1100, 1200])
    pad = "    "
    body = [f"for i in range({turns}) {{", '    let label = "x".upper()']
    for f in functions:
        for _ in range(r.randint(1, 2)):
            body.append(f"    shown = {call(r, f, False)}")
            body.append('    out = "${out} ${shown}"' if r.random() < 0.7 or f["returns"] != "number" else '    out = "${out} ${1 / shown}"')
    if r.random() < 0.15:
        body.append(f"    if i == 1026 {{\n        {r.choice(['g', 'h'])} = {r.choice(['none', 'true', '5'])}\n    }}")
    if r.random() < 0.15 and len(functions) > 1:
        a, b = r.sample(functions, 2)
        if a["kinds"] == b["kinds"] and a["typed"] == b["typed"] and a["returns"] == b["returns"]:
            body.append(f"    if i == 1027 {{\n        f{a['at']} = f{b['at']}\n    }}")
    body.append("    if out.len() > 400 {\n        print(out)\n        out = \"\"\n    }\n}")
    last = [f"let i = {r.choice([0, 3, 20000])}"] + [f"print({call(r, r.choice(functions), True)})" for _ in range(r.randint(1, 3))]
    if r.random() < 0.25:
        inner = "\n".join(pad + line for line in "\n".join(['let out = ""', "let shown = none", *body, "print(out, g, h, on, xs, ys, p, q)", "send(done, 1)"]).split("\n"))
        lines += ["let done = channel()", f"fn task() {{\n{inner}\n}}", "spawn(task)", "receive(done)"]
    else:
        lines += ['let out = ""', *body, "print(out)"]
    return "\n".join([*lines, "print(g, h, on, xs, ys, p, q)", *last]) + "\n"


def run(binary, text, folder):
    with open(os.path.join(folder, "main.kp"), "w") as file:
        file.write(text)
    done = subprocess.run([binary, "main.kp"], capture_output=True, text=True, timeout=60, cwd=folder)
    return done.returncode, done.stdout, done.stderr


def without_source(result):
    if "too much recursion" in result[2]:
        return result[0], result[1], "too much recursion"
    text = [line for line in result[2].splitlines() if not re.match(r"\s*(= with|\||\d+ \|)", line)]
    return result[0], result[1], text


different, kinds = 0, collections.Counter()
with tempfile.TemporaryDirectory() as folder:
    for seed in range(SEED, SEED + COUNT):
        text = program(seed)
        native, bytecode = text.replace("@", ""), text.replace("@", GUARD)
        old, new, slow = run(OLD, native, folder), run(NEW, native, folder), run(NEW, bytecode, folder)
        error = re.search(r"error(\[\w+\])?: (.*)", new[2] + new[1])
        kinds[re.sub(r"-?[\d.]+", "N", error.group(2))[:70] if error else "ran to the end"] += 1
        if old != new or without_source(new) != without_source(slow):
            different += 1
            if different <= 3:
                print("=== seed", seed, "old" if old != new else "bytecode", native, "OLD", *old, "NEW", *new, "BYTECODE", *slow, sep="\n")
print("programs", COUNT, "different", different)
for kind, count in kinds.most_common(15):
    print(count, kind)
