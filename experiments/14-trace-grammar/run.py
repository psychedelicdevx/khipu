import os, re, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
KHIPU, SEQUITUR, WORK = sys.argv[1], sys.argv[2], Path(sys.argv[3])
SIZES = {
    "fib": [19, 23, 27, 25],
    "fib_iterative": [1000, 10000, 100000, 73000],
    "loop": [30000, 300000, 3000000, 2200000],
    "nested_loops": [30, 100, 300, 263],
    "mandelbrot": [15, 30, 60, 47],
    "sieve": [1000, 10000, 100000, 73000],
    "matrix": [10, 20, 40, 33],
}


def trace(name, size, change=None):
    text = (ROOT / f"benchmarks/cpu/{name}.kp").read_text()
    text = re.sub(r"^(let N = )\d+", rf"\g<1>{size}", text, count=1, flags=re.M)
    if change:
        assert change[0] in text
        text = text.replace(*change)
    program = WORK / f"{name}-{size}.kp"
    program.write_text(text)
    out = WORK / f"{name}-{size}{'-changed' if change else ''}.trace"
    plain = subprocess.run([KHIPU, program], capture_output=True, check=True).stdout
    env = dict(os.environ, KHIPU_TRACE="instructions", KHIPU_TRACE_OUT=str(out))
    assert subprocess.run([KHIPU, program], env=env, capture_output=True, check=True).stdout == plain
    return out


def report(*args):
    print(subprocess.run([SEQUITUR, *map(str, args)], capture_output=True, text=True, check=True).stdout, end="", flush=True)


for name in sys.argv[4:] or SIZES:
    *growing, full, other = SIZES[name]
    for size in growing:
        print(f"== {name} N={size}")
        report(trace(name, size))
    subprocess.run([SEQUITUR, trace(name, growing[-1]), "-", "rules"], stdout=subprocess.DEVNULL, check=True)
    subprocess.run([sys.executable, Path(__file__).with_name("static.py"), SEQUITUR, WORK / f"{name}-{growing[-1]}.trace"], check=True)
    print(f"== {name} N={full} against N={other}")
    report(trace(name, full), trace(name, other), "rules")
    if name == "mandelbrot":
        print(f"== {name} N={full} against the same size half as wide")
        report(trace(name, full), trace(name, full, ("3.0 / N - 2.0", "1.5 / N - 1.0")))
    for path in WORK.glob(f"{name}-*.trace*"):
        path.unlink()
