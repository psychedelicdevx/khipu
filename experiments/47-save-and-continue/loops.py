import os, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor


class Loops:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = 0

    def number(self, names, depth=0):
        r = self.r
        pick = r.randrange(7 if depth < 2 else 3)
        if pick == 0:
            return str(r.randint(0, 9))
        if pick <= 2:
            return r.choice(names)
        a, b = self.number(names, depth + 1), self.number(names, depth + 1)
        if pick == 3:
            return f"({a} * 31 + {b}) % 10007"
        if pick == 4:
            return f"({a} + {b}) % 997"
        if pick == 5:
            return f"xs[{a} % len(xs)]" if r.random() < 0.6 else f"({a} - {b}) % 1009"
        return f"mix({a}, {b})"

    def test(self, names):
        return f"{self.number(names)} {self.r.choice(['<', '>', '==', '!=', '<=', '>='])} {self.number(names)}"

    def block(self, names, writable, depth, pad, looping):
        r, lines = self.r, []
        names, writable = list(names), list(writable)
        for _ in range(r.randint(1, 4)):
            pick = r.randrange(11)
            if pick < 4:
                lines.append(f"{r.choice(writable)} = {self.number(names)}")
            elif pick == 4:
                lines.append(f"xs[{self.number(names)} % len(xs)] = {self.number(names)}".replace("] % len", "] % len"))
            elif pick == 5:
                self.n += 1
                lines.append(f"let v{self.n} = {self.number(names)}")
                names.append(f"v{self.n}")
                writable.append(f"v{self.n}")
            elif pick == 6:
                body = self.block(names, writable, depth, pad + "    ", looping)
                lines.append(f"if {self.test(names)} {{\n{body}\n{pad}}}")
            elif pick == 7 and looping:
                lines.append(f"if {self.test(names)} && {self.number(names)} == 5 {{\n{pad}    {r.choice(['break', 'continue'])}\n{pad}}}")
            elif depth < 2:
                lines.append(self.loop(names, writable, depth, pad))
        if not lines:
            lines.append(f"{writable[0]} = {self.number(names)}")
        return "\n".join(pad + line for line in lines)

    def loop(self, names, writable, depth, pad):
        r = self.r
        self.n += 1
        n = self.n
        count = r.choice([3, 40, 900]) if depth else r.choice([20000, 300000, 3000000])
        kind = r.randrange(4)
        body = self.block([*names, f"i{n}"], writable, depth + 1, pad + "    ", True)
        if kind == 0:
            return f"let i{n} = 0\n{pad}while i{n} < {count} {{\n{pad}    i{n} = i{n} + 1\n{body}\n{pad}}}"
        if kind == 1:
            return f"for i{n} in xs {{\n{body}\n{pad}}}"
        if kind == 2:
            return f"for i{n} in range({r.randint(0, 9)}, {count}) {{\n{body}\n{pad}}}"
        return f"for i{n} in range({count}) {{\n{body}\n{pad}}}"

    def program(self):
        r = self.r
        parts = ["fn mix(a: number, b: number) -> number {\n    return (a * 7 + b * 3 + 1) % 10009\n}",
                 "let xs = " + r.choice(["range(50).map(fn(i: number) -> number { return i * 3 % 17 })", "[5, 3, 8, 1]", "range(30)"]),
                 "let a = 1", "let b = 2"]
        for f in range(r.randint(1, 3)):
            body = self.block(["a", "b", "p", "q"], ["a", "b", "q"], r.randint(0, 1), "    ", False)
            parts.append(f"fn work{f}(p: number) -> number {{\n    let q = p\n{body}\n    return q % 10007\n}}")
            self.functions = f + 1
        rounds = r.randint(2, 6)
        body = self.block(["a", "b", "round"], ["a", "b"], 0, "    ", False)
        calls = "\n".join(f"    a = (a + work{r.randrange(self.functions)}(round)) % 10007" for _ in range(r.randint(1, 3)))
        parts.append(f"for round in range({rounds}) {{\n{body}\n{calls}\n    print(round, a, b, xs.sum())\n}}")
        parts.append(self.block(["a", "b"], ["a", "b"], 0, "", False))
        parts.append("print(a, b, xs.slice(0, 4))")
        if r.random() < 0.5:
            parts.append("""let back = channel()
for name in range(3) {
    spawn(fn(name: number) {
        a = name
        send(back, [work0(name), a, b])
    }, name)
}
let all = [0, 0, 0]
for _ in range(3) {
    let got = receive(back)
    for at in range(3) {
        all[at] = all[at] + got[at]
    }
}
print(all)""")
        return "\n".join(parts) + "\n"


def one(seed):
    source = Loops(seed).program()
    r = random.Random(seed)
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "main.kp")
        open(path, "w").write(source)

        def run(command, limit, every="0"):
            try:
                done = subprocess.run(command, cwd=folder, capture_output=True, timeout=limit, env={**os.environ, "KHIPU_KEEP_EVERY": every})
                return done.returncode, done.stdout, b"\n".join(line for line in done.stderr.split(b"\n") if b"after its end" not in line and b"= with " not in line and line.strip() not in (b"|", b""))
            except subprocess.TimeoutExpired:
                return None

        expected = run([plain, "main.kp"], 6)
        if expected is None:
            return seed, "slow", 0, None
        command = [tried, "--keep", "state", "main.kp"]
        got = run(command, 60)
        kills = 0
        if got:
            os.remove(os.path.join(folder, "state"))
            while kills < 400:
                got = run(command, r.uniform(0.02, 0.25) if kills < 60 else 60)
                if got is not None:
                    break
                kills += 1
        race = b"in a spawned task"
        if got and race in got[2] and race in expected[2]:
            got, expected = got[:2], expected[:2]
        return seed, "same" if got == expected else "WRONG", kills, (got, expected)


if __name__ == "__main__":
    plain, tried = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
    from collections import Counter
    results, total = Counter(), 0
    with ThreadPoolExecutor(5) as pool:
        for seed, what, kills, pair in pool.map(one, range(int(sys.argv[3]), int(sys.argv[4]) + 1)):
            results[what] += 1
            total += kills
            if what == "WRONG":
                print("WRONG", seed, "kills", kills, str(pair[0])[-300:], "expected", str(pair[1])[-300:], flush=True)
    print(dict(results), "kills", total)
