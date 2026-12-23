"""usage: check.py <khipu> right|faults|time <form> <pair>..."""
import json
import random
import re
import statistics
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import judge
from pairs import HELD_OUT, KNOWN, Pair, faults

KHIPU, WHAT, FORM = sys.argv[1:4]
NAMES = [n for a in sys.argv[4:] for n in (KNOWN if a == "known" else HELD_OUT if a == "held" else [a])]
FOLDER = Path(tempfile.mkdtemp(prefix="round-trip-"))


def khipu(text, *args, limit=20):
    with tempfile.NamedTemporaryFile("w", suffix=".kp", dir=FOLDER, delete=False) as f:
        f.write(text)
    try:
        done = subprocess.run([KHIPU, *args, f.name], capture_output=True, text=True, timeout=limit)
        return done.returncode, done.stdout + done.stderr
    except subprocess.TimeoutExpired:
        return None, "never ended"
    finally:
        Path(f.name).unlink()


def failures(out):
    return "\n".join(l for l in out.split("\n") if l.startswith(("  ✗", "error")))


def strict(pair):
    if "+changed" not in FORM:
        return False
    return all(khipu(pair.program(FORM, True, salt=str(i)), "test")[0] == 0 for i in range(100))


def right(name):
    pair = Pair(name)
    one = strict(pair)
    bad = []
    for i in range(100):
        code, out = khipu(pair.program(FORM, one, salt=str(100 + i)), "test")
        if code != 0 or "no random calls" in out:
            bad.append(failures(out) or out)
    print(f"{name}: {'one spelling' if one else 'settles'}, {len(bad)} of 100 seeds failed")
    for text in sorted(set(bad))[:6]:
        print("   ", text.replace("\n", "\n    ")[:600])


class Judge:
    def __init__(self, pair):
        self.pair = pair
        made = judge.values_program(pair, 12000 if pair.requires else 3000, 45)
        code, out = khipu(judge.keeps_requires(pair, made), "run", limit=120)
        assert code == 0, out[-800:]
        self.values = [v for v, ok in zip(made, out.split()) if ok == "true"][:3000]
        code, self.written = khipu(judge.writes(pair, pair.source, self.values), "run", limit=120)
        assert code == 0, self.written[-800:]
        r = random.Random(46)
        texts = [json.loads(line) for line in self.written.split("\n") if line]
        self.texts = [judge.change(r.choice(texts), r) for _ in range(3000)] + texts[:500]
        code, self.back = khipu(judge.reads(pair, pair.source, self.texts), "run", limit=120)
        assert code == 0, self.back[-800:]

    def changes(self, text):
        for program, before in ((judge.writes(self.pair, text, self.values), self.written),
                                (judge.reads(self.pair, text, self.texts), self.back)):
            if khipu(program, "run", limit=5)[1] != before:
                return True
        return False


def try_faults(name):
    pair = Pair(name)
    one = strict(pair)
    plain = FORM.replace("+changed", "")
    judging = Judge(pair)

    def one_fault(fault):
        line, old, new, text = fault
        if khipu(text, "check")[0] != 0:
            return "refused", fault, ""
        code, out = khipu(pair.program(FORM, one, text=text), "test", limit=60)
        if code == 1 and "failed" in out:
            return "found", fault, failures(out)
        if code != 0:
            return "stopped", fault, out[-300:]
        if not judging.changes(text):
            return "same", fault, ""
        return "missed", fault, out

    with ThreadPoolExecutor(3) as pool:
        results = list(pool.map(one_fault, faults(pair.source)))
    count = {k: sum(r[0] == k for r in results) for k in ("refused", "same", "found", "missed", "stopped")}
    print(f"{name} [{'one spelling' if one else 'settles'}, {len(judging.values)} values] {count}", flush=True)
    for kind, (line, old, new, _), out in results:
        if kind in ("missed", "stopped"):
            note = "; ".join(re.findall(r"no random calls, .*", out))
            print(f"    {kind} {name}.kp:{line}: {old[:70]} -> {new[:40] or 'nothing'} {note}")
    return count["found"], count["found"] + count["missed"] + count["stopped"]


def timing(name):
    pair = Pair(name)
    text = pair.program(FORM, False)
    took = []
    for _ in range(9):
        start = time.perf_counter()
        khipu(text, "test")
        took.append((time.perf_counter() - start) * 1000)
    print(f"{name}: {statistics.median(took):.0f} ms ({min(took):.0f} to {max(took):.0f})")


if WHAT == "faults":
    totals = [try_faults(name) for name in NAMES]
    found, all_ = map(sum, zip(*totals))
    print(f"{FORM}: {found} of {all_} found, {100 * found / all_:.0f}%")
else:
    for name in NAMES:
        (right if WHAT == "right" else timing)(name)
FOLDER.rmdir()
