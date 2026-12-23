import json, os, re, statistics, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / "target" / "llvm-ceiling"
BINARIES = {name: ROOT / "target" / f"khipu-{name}" for name in ("hook", "new", "counter", "cold")}
MODES = {"cranelift": None, "O2": "-O2", "O3": "-O3"}
LOWERINGS = {"cranelift": None, "constants and branches": "new", "and the trampoline": "cold", "O2": "-O2"}
EXTRA = {
    "O2 scalar": "-O2 -fno-vectorize -fno-slp-vectorize",
    "O2 scalar, no unroll": "-O2 -fno-vectorize -fno-slp-vectorize -fno-unroll-loops",
    "O2 scalar, no unroll, no inline": "-O2 -fno-vectorize -fno-slp-vectorize -fno-unroll-loops -fno-inline",
}
CPU = ["fib", "fib_iterative", "loop", "nested_loops", "sieve", "matrix", "mandelbrot"]


def once(name, flags):
    env = {k: v for k, v in os.environ.items() if not k.startswith("KHIPU")}
    binary = BINARIES.get(flags, BINARIES["hook"])
    if flags and flags not in BINARIES:
        env |= {"KHIPU_CLANG": flags, "KHIPU_CLANG_DIR": str(WORK)}
    start = time.perf_counter()
    run = subprocess.run([binary, WORK / f"{name}.kp"], env=env, capture_output=True, text=True)
    wall = (time.perf_counter() - start) * 1000
    found = re.search(r"kernel-ns (\d+) entries (\d+)", run.stderr)
    assert run.returncode == 0, (name, flags, run.stderr)
    return int(found[1]) / 1e6 if found else 0.0, wall, run.stdout, run.stderr, int(found[2]) if found else 0


def main():
    command, runs = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 11
    modes = LOWERINGS if "lowerings" in sys.argv else {"cranelift": None, "O2": "-O2"} | EXTRA if "extra" in sys.argv else MODES
    WORK.mkdir(parents=True, exist_ok=True)
    suite = [b for b in json.loads((ROOT / "benchmarks/suite.json").read_text())["benchmarks"] if b["name"] not in ("empty", "strings", "parallel")]
    for b in suite:
        text = (ROOT / f"benchmarks/{b['path']}.kp").read_text()
        (WORK / f"{b['name']}.kp").write_text(re.sub(r"^(let N = )\d+", rf"\g<1>{b['sustained']}", text, count=1, flags=re.M))
    if command == "prepare":
        for b in suite:
            outputs = {mode: once(b["name"], flags) for mode, flags in modes.items()}
            notes = {line for o in outputs.values() for line in o[3].splitlines() if "kernel-ns" not in line}
            print(b["name"], outputs["cranelift"][4], "entries", "same" if len({o[2] for o in outputs.values()}) == 1 else "DIFFERENT", *notes)
        return
    gains = {mode: [] for mode in modes}
    for b in suite:
        times = {mode: [] for mode in modes}
        seen = set()
        for _ in range(runs):
            for mode, flags in modes.items():
                kernel, _, output, _, _ = once(b["name"], flags)
                times[mode].append(kernel)
                seen.add(output)
        assert len(seen) == 1, b["name"]
        base = statistics.median(times["cranelift"])
        row = [f"{b['name']:14}"]
        for mode, t in times.items():
            middle = statistics.median(t)
            row.append(f"{mode} {middle:.2f} ({min(t):.2f}-{max(t):.2f}) {base / middle:.2f}x")
            if b["name"] in CPU:
                gains[mode].append(base / middle)
        print(" | ".join(row), flush=True)
    for mode, g in gains.items():
        print(f"median gain over {len(g)} cpu benchmarks, {mode}: {statistics.median(g):.2f}x")


main()
