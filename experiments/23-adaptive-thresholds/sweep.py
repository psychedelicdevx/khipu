import os
import subprocess
import sys
from pathlib import Path
from statistics import median

HERE = Path(__file__).parent
ROOT = HERE.parent.parent
KHIPU = ROOT / "target" / "release" / "khipu"
SCRATCH = ROOT / "target" / "sweep"
CPU = ROOT / "benchmarks"
CALLS = [1, 4, 16, 64, 256, 1024, 1_000_000]
WORKERS = [1, 2, 4, 6, 8, 10, 14]
TASKS = [1, 2, 4, 8, 16, 64, 512, 4096]
GC = [2_048, 8_192, 32_768, 131_072, 524_288, 2_097_152]
MANY_CALLS = [64, 1_024, 4_096, 16_384, 65_536, 262_144, 1_000_000]
SWEEPS = {
    "more-calls": ("CALLS", MANY_CALLS, {
        "fib 22": (CPU / "cpu/fib.kp", {"N": 22}),
        "fib 26": (CPU / "cpu/fib.kp", {"N": 26}),
        "fib 32": (CPU / "cpu/fib.kp", {"N": 32}),
        "calls": (CPU / "functions/calls.kp", {"N": 3_000_000}),
        "300 functions, 1,000 calls": (None, {"CALLS": 1_000}),
        "300 functions, 20,000 calls": (None, {"CALLS": 20_000}),
    }),
    "calls": ("CALLS", CALLS, {
        "fib 32": (CPU / "cpu/fib.kp", {"N": 32}),
        "fib 18": (CPU / "cpu/fib.kp", {"N": 18}),
        "calls": (CPU / "functions/calls.kp", {"N": 3_000_000}),
        "300 functions, 100 calls": (None, {"CALLS": 100}),
        "300 functions, 1,000 calls": (None, {"CALLS": 1_000}),
        "300 functions, 20,000 calls": (None, {"CALLS": 20_000}),
    }),
    "workers": ("WORKERS", WORKERS, {
        "8 tasks, 40M turns": (HERE / "chunks.kp", {"TASKS": 8}),
        "64 tasks, 400M turns": (HERE / "chunks.kp", {"TASKS": 64, "WORK": 400_000_000}),
        "2,000 tasks, 40K turns": (HERE / "chunks.kp", {"TASKS": 2_000, "WORK": 40_000}),
        "parallel, cold": (CPU / "concurrency/parallel.kp", {"N": 100_000}),
    }),
    "chunks": ("TASKS", TASKS, {
        "400K turns": (HERE / "chunks.kp", {"WORK": 409_600}),
        "40M turns": (HERE / "chunks.kp", {"WORK": 40_960_000}),
        "400M turns": (HERE / "chunks.kp", {"WORK": 409_600_000}),
    }),
    "gc": ("GC", GC, {
        "records": (CPU / "collections/records.kp", {"N": 2_000_000}),
        "keep": (HERE / "keep.kp", {}),
        "drop": (HERE / "drop.kp", {}),
        "cycles": (HERE / "cycles.kp", {}),
    }),
}


def many():
    functions = "".join(f"fn f{n}(x: number) -> number {{\n    if x > {n} {{\n        return x * {n + 2} - {n}\n    }}\n    return x + {n}\n}}\n" for n in range(300))
    calls = "".join(f"    total = (total + f{n}(turn)) % 1000003\n" for n in range(300))
    return f'{functions}let CALLS = 100\nlet total = 0\nfor turn in range(CALLS) {{\n    let text = "a".upper()\n{calls}}}\nprint(total)\n'


def program(path, sizes, name):
    text = path.read_text() if path else many()
    for key, value in sizes.items():
        before = text
        lines = [f"let {key} = {value}" if line.startswith(f"let {key} = ") else line for line in text.split("\n")]
        text = "\n".join(lines)
        if text == before and f"let {key} = {value}" not in text:
            sys.exit(f"{path} has no 'let {key} ='")
    out = SCRATCH / f"{name}.kp"
    out.write_text(text)
    return out


def once(path, env):
    line = subprocess.run([SCRATCH / "energy", KHIPU, path], env={**os.environ, **env}, capture_output=True, text=True, check=True).stdout.split()
    if line[0] != "0" or line[5] != "0":
        sys.exit(f"{path} failed with {env}: {line}")
    return int(line[1]) / 1e6, int(line[2]) / 1e6


def main():
    SCRATCH.mkdir(parents=True, exist_ok=True)
    subprocess.run(["cc", "-O2", "-o", SCRATCH / "energy", HERE / "energy.c"], check=True)
    knob, values, loads = SWEEPS[sys.argv[1]]
    runs = int(sys.argv[2])
    for number, (label, (path, sizes)) in enumerate(loads.items()):
        if len(sys.argv) > 3 and sys.argv[3] != str(number):
            continue
        files = {}
        for value in values:
            here = {**sizes, "TASKS": value} if knob == "TASKS" else sizes
            files[value] = program(path, here, f"{sys.argv[1]}-{number}-{value}")
        taken = {value: [] for value in values}
        for _ in range(runs):
            for value in values:
                taken[value].append(once(files[value], {} if knob == "TASKS" else {knob: str(value)}))
        cost = {value: [ms * mj for ms, mj in taken[value]] for value in values}
        best = min(values, key=lambda value: median(cost[value]))
        print(f"\n{label}\n| {knob} | time ms | energy mJ | mJ x ms | range | against best |\n|---|---|---|---|---|---|")
        for value in values:
            mark = " *" if min(cost[value]) <= max(cost[best]) else ""
            print(f"| {value:,} | {median(ms for ms, _ in taken[value]):.1f} | {median(mj for _, mj in taken[value]):.1f} | {median(cost[value]):.0f} | {min(cost[value]):.0f} to {max(cost[value]):.0f} | {median(cost[value]) / median(cost[best]):.2f}{mark} |")


main()
