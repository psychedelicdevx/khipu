import sys
import tempfile
from pathlib import Path

from spent import median, run

LOOPS = {
    "many": ("let total@ = 0", "total@ = (total@ + i@ * seed@) % 1000003", 1_000_000),
    "dice": (
        "let total@ = 0\nlet state@ = seed@",
        "state@ = (state@ * 16807) % 2147483647\nlet x@ = state@ / 2147483647\nstate@ = (state@ * 16807) % 2147483647\n"
        "let y@ = state@ / 2147483647\nif x@ * x@ + y@ * y@ < 1 {\ntotal@ = total@ + 1\n}",
        500_000,
    ),
    "orbit": ("let total@ = seed@ / 1000", "total@ = 3.7 * total@ * (1 - total@)", 4_000_000),
    "harmonic": ("let total@ = 0", "total@ = total@ + seed@ / (i@ + 1)", 4_000_000),
    "collatz": (
        "let total@ = 0\nlet n@ = 1000003 + seed@",
        "if n@ % 2 == 0 {\nn@ = n@ / 2\n} else {\nn@ = 3 * n@ + 1\n}\nif n@ == 1 {\nn@ = seed@ + i@\ntotal@ = total@ + 1\n}",
        1_000_000,
    ),
    "full": (
        "let total@ = 0\nlet a@ = 0\nlet b@ = 0\nlet c@ = 0",
        "a@ = a@ + i@ % 7\nb@ = b@ + (i@ + seed@) % 11\nc@ = c@ + (i@ * seed@) % 13\ntotal@ = a@ + b@ + c@",
        1_000_000,
    ),
}


def program(name, copies, tasks, each, turns):
    before, body, _ = LOOPS[name]
    marks = "abcd"[:copies]
    lines = ["let results = channel()", "fn work(first: number) {", "let sum = 0", f"for part in range({each // copies}) {{"]
    for at, mark in enumerate(marks):
        lines.append(f"let seed_{mark} = first + part * {copies} + {at}\nlet i_{mark} = 0")
        lines.append(before.replace("@", f"_{mark}"))
    lines.append("while " + " && ".join(f"i_{mark} < {turns}" for mark in marks) + " {")
    for mark in marks:
        lines.append(body.replace("@", f"_{mark}") + f"\ni_{mark} = i_{mark} + 1")
    lines.append("}")
    lines += [f"sum = sum + total_{mark}" for mark in marks]
    lines += ["}", "send(results, sum)", "}", f"for at in range({tasks}) {{", f"spawn(work, at * {each} + 1)", "}"]
    lines += ["let totals = []", f"for _ in range({tasks}) {{", "push(totals, receive(results))", "}", "print(totals.sorted())"]
    return "\n".join(lines) + "\n"


binary, runs, settings, names = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(","), sys.argv[4].split(",")
scale = int(sys.argv[5]) if len(sys.argv) > 5 else 1
with tempfile.TemporaryDirectory() as folder:
    for setting in settings:
        tasks, each = map(int, setting.split("x"))
        for name in names:
            paths = {}
            for copies in (1, 2, 3, 4):
                if each % copies == 0:
                    paths[copies] = Path(folder) / f"{name}{copies}.kp"
                    paths[copies].write_text(program(name, copies, tasks, each, LOOPS[name][2] * scale))
            samples, outputs = {copies: [] for copies in paths}, set()
            for turn in range(runs + 1):
                for copies, path in paths.items():
                    sample, result = run([binary, path])
                    outputs.add(result)
                    if turn:
                        samples[copies].append(sample)
            assert len(outputs) == 1 and next(iter(outputs))[0] == 0, (name, outputs)
            first = {field: median(samples[1], field)[0] for field in ("ms", "cpu", "mj")}
            for copies, took in samples.items():
                ms, low, high = median(took, "ms")
                cells = [f"{field} {first[field] / median(took, field)[0]:.2f}x" for field in ("ms", "cpu", "mj")]
                share = median(took, "performance")[0]
                print(f"{setting:6} {name:9} {copies}  {ms:7.1f} ms ({low:.1f}-{high:.1f})  {median(took, 'mj')[0]:7.0f} mJ  {share:4.0%} on P  " + "  ".join(cells), flush=True)
