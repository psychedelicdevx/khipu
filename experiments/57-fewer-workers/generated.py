import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HEAD = """let out = channel()
let base = {base}
let shared = {{ items: [1, 2, 3], name: "s" }}

fn spin(seed: number, turns: number) -> number {{
    let total = seed
    let i = 0
    while i < turns {{
        total = (total * 31 + i * seed + base) % 1000003
        i = i + 1
    }}
    return total
}}

fn plain(n: number, turns: number, to: channel) {{
    base = base + 1
    push(shared.items, n)
    send(to, spin(n, turns) + len(shared.items) + base)
}}

fn pass(turns: number, left: channel, right: channel) {{
    let got = receive(left)
    send(right, got + spin(got, turns))
}}

fn worker(turns: number, jobs: channel, to: channel) {{
    let job = receive(jobs)
    while job != none {{
        send(to, spin(job, turns))
        job = receive(jobs)
    }}
}}

fn tree(depth: number, turns: number, to: channel) {{
    if depth == 0 {{
        send(to, spin(1, turns))
        return
    }}
    let mine = channel()
    spawn(tree, depth - 1, turns, mine)
    spawn(tree, depth - 1, turns, mine)
    send(to, receive(mine) + receive(mine) + 1)
}}

fn meet(mine: channel, yours: channel, n: number, to: channel) {{
    send(yours, n)
    send(to, receive(mine) * 2)
}}

fn fails(n: number, turns: number, to: channel) {{
    let total = spin(n, turns)
    print([1, 2][total + 5])
    send(to, 1)
}}

fn stuck(turns: number, never: channel) {{
    spin(1, turns)
    receive(never)
}}

fn sum(from_channel: channel, count: number) -> number {{
    let total = 0
    for _ in range(count) {{
        total = total + receive(from_channel)
    }}
    return total
}}

"""


def turns(r):
    return r.choice([0, 0, 3, 100, 1000, 1000, 20000, r.choice([0, 300000])])


def part(r, at):
    kind = r.choice(["plain", "plain", "plain", "mixed", "ring", "workers", "tree", "meet", "late"])
    to, many = f"to{at}", r.choice([1, 5, 12, 40, 300, 1500])
    lines, done = [f"let {to} = channel()"], many
    if kind == "plain":
        lines += [f"for n in range({many}) {{", f"    spawn(plain, n, {turns(r)}, {to})", "}"]
    elif kind == "mixed":
        long, often = r.choice([20000, 300000]), r.choice([7, 50, 211])
        lines += [f"for n in range({many}) {{", f"    if n % {often} == {often - 1} {{", f"        spawn(plain, n, {long}, {to})", "    } else {", f"        spawn(plain, n, {r.choice([0, 100])}, {to})", "    }", "}"]
    elif kind == "ring":
        many = min(many, 300)
        lines += [f"let first{at} = channel()", f"let left{at} = first{at}", f"for _ in range({many}) {{", "    let right = channel()", f"    spawn(pass, {r.choice([0, 10, 1000])}, left{at}, right)", f"    left{at} = right", "}", f"send(first{at}, 1)", f"send({to}, receive(left{at}) % 1000003)"]
        done = 1
    elif kind == "workers":
        lines += [f"let jobs{at} = channel()", f"for _ in range({r.choice([1, 4, 10, 25])}) {{", f"    spawn(worker, {turns(r)}, jobs{at}, {to})", "}", f"for n in range({many}) {{", f"    send(jobs{at}, n)", "}", f"close(jobs{at})"]
    elif kind == "tree":
        lines += [f"spawn(tree, {r.randint(1, 7)}, {r.choice([0, 100, 1000])}, {to})"]
        done = 1
    elif kind == "meet":
        many = min(many, 300)
        lines += [f"for n in range({many}) {{", "    let mine = channel()", "    let yours = channel()", f"    spawn(meet, mine, yours, n, {to})", f"    spawn(meet, yours, mine, n + 1, {to})", "}"]
        done = 2 * many
    else:
        many = min(many, 300)
        lines += [f"let gate{at} = channel()", f"for _ in range({many}) {{", f"    spawn(pass, {r.choice([0, 1000])}, gate{at}, {to})", "}", f"for n in range({many}) {{", f"    spawn(plain, 7, {turns(r) % 20001}, gate{at})", "}"]
    return lines, f'print("{kind} ${{sum({to}, {done})}}")'


def program(r):
    lines, sums = [], []
    parts = r.randint(2, 6)
    broken = r.choice(["", "", "", "", "fails", "fails", "stuck", "all stuck"])
    where = r.randrange(parts)
    for at in range(parts):
        text, total = part(r, at)
        lines += text
        if broken and at == where:
            lines += [f"spawn(fails, 1, {turns(r)}, out)"] if broken == "fails" else ["let never = channel()", f"for _ in range({r.choice([1, 40])}) {{", f"    spawn(stuck, {turns(r)}, never)", "}"]
        lines += [total] if r.random() < 0.5 else []
        sums += [] if lines[-1] == total else [total]
    lines += sums
    if broken in ("fails", "all stuck"):
        lines.append("receive(out)")
    return HEAD.format(base=r.randint(1, 9)) + "\n".join(lines) + "\n"


def outcome(command):
    try:
        ran = subprocess.run(command, capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        return "did not end", "", ""
    errors = re.sub(r"\S*\.kp", "", ran.stderr)
    return ran.returncode, ran.stdout if ran.returncode == 0 or "deadlock" in errors else "", errors


def check(at):
    path = folder / f"{at}.kp"
    path.write_text(program(random.Random(at)))
    wanted, got = outcome([before, path]), outcome([after, path])
    if wanted != got:
        return at, wanted[0], [wanted, got]
    if replay:
        tape = folder / f"{at}.tape"
        recorded, replayed = outcome([after, "--record", tape, path]), outcome([after, "replay", tape])
        tape.unlink(missing_ok=True)
        if recorded != wanted or replayed[:2] != wanted[:2]:
            return at, wanted[0], [wanted, recorded, replayed]
    path.unlink()
    return at, wanted[0], None


before, after, first, count, folder = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), Path(sys.argv[5])
replay = len(sys.argv) > 6
folder.mkdir(exist_ok=True)
with ThreadPoolExecutor(3) as pool:
    results = list(pool.map(check, range(first, first + count)))
different = [result for result in results if result[2]]
for at, _, runs in different[:3]:
    print(at, *(repr(run)[-600:] for run in runs), sep="\n  ")
codes = [code for _, code, _ in results]
print(f"{count} programs, {codes.count(1)} end with an error, {codes.count('did not end')} did not end, different: {[at for at, *_ in different]}")
