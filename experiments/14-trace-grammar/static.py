import array, collections, random, re, subprocess, sys

SEQUITUR, TRACES = sys.argv[1], sys.argv[2:]
BRANCH = re.compile(r"Jump(Unless|If)|ForNext|Test\(")
FRAME = re.compile(r"Call|Return")


def variables(op, kinds):
    slots = re.findall(r"\d+", op)
    name = op.split("(")[0]
    space = "g" if "Global" in name else "l"
    count = {"GetLocal": 1, "GetGlobal": 1, "UpdateLocal": 1, "UpdateGlobal": 1, "MoveLocal": 1, "ReturnLocal": 1,
             "LocalAddConst": 1, "LocalSubConst": 1, "UpdateLocalConst": 1, "UpdateGlobalConst": 1, "JumpUnlessLocalConst": 1,
             "BinaryLocals": 2, "JumpUnlessLocals": 2, "UpdateLocalWithLocal": 2, "UpdateGlobalWithGlobal": 2, "IndexLocals": 2}.get(name, 0)
    return [space + slot for slot in slots[:count]]


for path in TRACES:
    trace = array.array("I", open(path, "rb").read())
    names = [line.split("\t") for line in open(path + ".names").read().splitlines()]
    trace = [s for s in trace if not names[s][0].startswith("prelude.")]
    heads = {n[0] for n in names if n[2].startswith("ForNext")}
    for n in names:
        place, ip = n[0].rsplit("@", 1)
        if n[2].startswith("Loop"):
            heads.add(f"{place}@{int(ip) + 1}")
        if ip == "0":
            heads.add(n[0])
    cut = [n[0] in heads for n in names]
    paths, last = collections.Counter(), 0
    for i, s in enumerate(trace):
        if cut[s] and i > last:
            paths[tuple(trace[last:i])] += 1
            last = i
    paths[tuple(trace[last:])] += 1
    best = sorted(paths.items(), key=lambda p: -len(p[0]) * p[1])[:20]
    share = sum(len(p) * n for p, n in best) / len(trace)
    print(f"{path.split('/')[-1]}: {len(paths)} static paths, twenty cover {100 * share:.2f}% as {sum(len(p) for p, _ in best)} instructions")
    random.Random(1).shuffle(trace)
    open(path + "-shuffled", "wb").write(array.array("I", trace).tobytes())
    open(path + "-shuffled.names", "w").write(open(path + ".names").read())
    print("  shuffled:", *subprocess.run([SEQUITUR, path + "-shuffled"], capture_output=True, text=True, check=True).stdout.splitlines()[1:], sep="\n  ")
    total = collections.Counter()
    for rule in open(path + ".rules").read().split("\n\n"):
        hits, *rows = rule.strip().splitlines()
        hits = int(hits)
        seen, frame = set(), 0
        for row in rows:
            _, _, op, kinds = row.split("\t")
            total["instructions"] += hits
            total["branches"] += hits * bool(BRANCH.match(op))
            total["returns"] += hits * op.startswith("Return")
            total["checks"] += hits * len(kinds.replace("0", ""))
            frame += bool(FRAME.match(op))
            for variable in variables(op, kinds):
                total["first reads"] += hits * ((frame, variable) not in seen)
                seen.add((frame, variable))
        total["entries"] += hits
    n = total["instructions"]
    print("  per 100 instructions in a rule: " + ", ".join(f"{k} {100 * v / n:.1f}" for k, v in total.items() if k != "instructions"))
