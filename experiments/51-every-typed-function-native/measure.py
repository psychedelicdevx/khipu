"""measure.py time <runs> <khipu> <hand>
measure.py profile <khipu>

Run from the root of the repository. `time` runs each program in turn on the bytecode, on a copy of the same
build, and by hand. `profile` runs each with more turns of its outer loop and counts where samples land."""

import collections
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

E = "experiments/"
PROGRAMS = {
    "page": ("43-builtins-read-in-place", "range(140)", "range(3000)"),
    "slugs": ("43-builtins-read-in-place", "range(100000)", "range(2500000)"),
    "table": ("43-builtins-read-in-place", "range(14)", "range(350)"),
    "words": ("28-eight-byte-values", "range(500)", "range(8000)"),
    "json": ("28-eight-byte-values", "range(120)", "range(2000)"),
    "inventory": ("28-eight-byte-values", "range(1000)", "range(16000)"),
    "tree": ("28-eight-byte-values", "range(60)", "range(1000)"),
    "handler": ("51-every-typed-function-native", "range(100000)", "range(2500000)"),
}
KINDS = [
    ("allocator", r"malloc|free|realloc|calloc|xzm|nanov2|tiny_|szone|bzero|__rdl|__rust_(alloc|dealloc|realloc)|madvise"),
    ("collector", r"gc::|::retain|Tracked"),
    ("counting and dropping", r"drop_in_place|drop_slow|Drop|Rc<|::clone"),
    ("interpreter loop", r"Vm::execute|Vm>::execute|vm::Vm"),
    ("fields, items, comparing", r"field_of|get_field|set_field|index_into|FieldCache|value::equal|compare_equal|value::binary|vm::position|native::entry|native::counted"),
]


def spread(values):
    return f"{statistics.median(values):6.1f} ({min(values):.1f} to {max(values):.1f})"


def timed(command):
    start = time.perf_counter()
    out = subprocess.run(command, stdout=subprocess.PIPE, check=True).stdout
    return (time.perf_counter() - start) * 1000, out


def times(runs, khipu, hand):
    again = tempfile.mkdtemp() + "/khipu"
    shutil.copy(khipu, again)
    nothing = {side: [] for side in (khipu, hand)}
    for _ in range(runs + 1):
        nothing[khipu].append(timed([khipu, "benchmarks/startup/empty.kp"])[0])
        nothing[hand].append(timed([hand])[0])
    start = statistics.median(nothing[khipu][1:]) - statistics.median(nothing[hand][1:])
    print(f"start-up {spread(nothing[khipu][1:])}, by hand {spread(nothing[hand][1:])}")
    ratios = []
    for name, (folder, *_) in PROGRAMS.items():
        ways = [[khipu, f"{E}{folder}/{name}.kp"], [again, f"{E}{folder}/{name}.kp"], [hand, name]]
        rows, answers = [[], [], []], set()
        for turn in range(runs + 1):
            for at in range(3):
                way = (at + turn) % 3
                took, out = timed(ways[way])
                answers.add(out)
                if turn:
                    rows[way].append(took)
        if len(answers) != 1:
            sys.exit(f"{name} gave different answers")
        middle = [statistics.median(row) for row in rows]
        ratios.append(middle[0] / (middle[2] + start))
        print(f"{name:10} {spread(rows[0])}  again {middle[0] / middle[1]:.2f}  by hand {spread(rows[2])}  {ratios[-1]:.2f}", flush=True)
    print(f"median {statistics.median(ratios):.2f}")


def leaves(text):
    top = text.split("Sort by top of stack")[1].split("Binary Images")[0]
    names = collections.Counter()
    for line in top.splitlines()[1:]:
        found = re.match(r"\s+(.*?)\s{2,}(\d+)$", line)
        if found:
            names[found[1]] += int(found[2])
    return names


def profile(khipu):
    folder = tempfile.mkdtemp()
    print("samples in", folder)
    for name, (where, few, many) in PROGRAMS.items():
        with open(f"{E}{where}/{name}.kp") as file:
            source = file.read()
        assert source.count(few) == 1
        with open(f"{folder}/{name}.kp", "w") as file:
            file.write(source.replace(few, many))
        running = subprocess.Popen([khipu, f"{folder}/{name}.kp"], stdout=subprocess.DEVNULL)
        time.sleep(0.2)
        subprocess.run(["sample", str(running.pid), "2", "1", "-mayDie", "-file", f"{folder}/{name}.txt"], capture_output=True)
        running.kill()
        running.wait()
        with open(f"{folder}/{name}.txt") as file:
            names = leaves(file.read())
        whole = sum(names.values())
        kinds = collections.Counter()
        for symbol, count in names.items():
            kinds[next((kind for kind, pattern in KINDS if re.search(pattern, symbol)), "built-ins and the rest")] += count
        print(f"{name}, {whole} samples: " + ", ".join(f"{kind} {100 * count / whole:.0f}%" for kind, count in kinds.most_common()))
        for symbol, count in names.most_common(int(os.environ.get("TOP", "0"))):
            print(f"    {100 * count / whole:5.1f}%  {symbol[:140]}")


if sys.argv[1] == "time":
    times(int(sys.argv[2]), sys.argv[3], sys.argv[4])
else:
    profile(sys.argv[2])
