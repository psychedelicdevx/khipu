import os, re, subprocess, sys
from pathlib import Path

WORK = Path(sys.argv[1])
NOPS = "  nop\n" * int(os.environ.get("OFFSET", 0))
BLOCKS = ["loop", "fib_iterative", "nested_loops", "matrix", "mandelbrot"]
SPILLED = {"nested_loops": [("fmul d0, d1, d0", "ldr q1, [sp, #16]\n  fmul d0, d1, d0\n  str q1, [sp, #16]"), ("fadd d4, d4, d2", "ldr q4, [sp]\n  fadd d4, d4, d2\n  str q4, [sp]")]}
DRIVER = r"""
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
typedef struct { union { double f[32]; uint64_t fu[32]; }; uint64_t x[32]; } Regs;
typedef struct { double *data; double len; } Row;
typedef int (*Run)(Regs *);
#define N 150
static double cells[2][N][N]; static Row rows[2][N];
static uint64_t sum(Regs *r, uint64_t h) { for (int i = 0; i < 32; i++) if (LIVE >> i & 1) h = h * 31 + r->fu[i]; return h; }
static uint64_t work(Run run) {
  Regs r; uint64_t h = 0; memset(&r, 0, sizeof r);
  switch (KIND) {
  case 0: for (int t = 0; t < 4; t++) { r.f[30] = 0; r.f[2] = t; r.f[1] = 1e6; r.f[20] = 1; run(&r); h = sum(&r, h); } break;
  case 1: for (int t = 0; t < 4000; t++) { r.f[16] = 0; r.f[0] = 0; r.f[17] = 1; r.f[29] = 1000; r.f[20] = 1; run(&r); h = sum(&r, h); } break;
  case 2: r.f[4] = 0; for (int i = 0; i < 1000; i++) { r.f[1] = i; r.x[27] = 0; r.x[20] = 2000; r.x[22] = r.x[24] = r.x[25] = 1; r.x[26] = 7; r.x[16] = 0x4924924924924925; r.f[20] = 0x1p53; run(&r); h = sum(&r, h); } break;
  case 3: for (int i = 0; i < N; i++) for (int j = 0; j < N; j++) { r.f[4] = 0; r.x[12] = 0; r.x[6] = N; r.x[8] = (uint64_t)cells[0][i]; r.x[5] = (uint64_t)rows[1]; r.x[11] = j; r.x[10] = 1; r.f[16] = r.f[2] = N; r.f[31] = j; r.x[16] = r.x[17] = N; run(&r); h = sum(&r, h); } break;
  default: for (int py = 0; py < 250; py++) for (int px = 0; px < 250; px++) { r.f[3] = r.f[16] = r.f[17] = 0; r.f[4] = px * 3.0 / 250 - 2; r.f[5] = py * 2.0 / 250 - 1; r.f[20] = 50; r.f[21] = 4; r.f[22] = 1; run(&r); h = sum(&r, h); }
  }
  return h;
}
int main(void) {
  for (int s = 0; s < 2; s++) for (int i = 0; i < N; i++) { rows[s][i] = (Row){ cells[s][i], N }; for (int j = 0; j < N; j++) cells[s][i][j] = (i * j + 1 + 2 * s) % 10; }
  extern int VERSIONS_LIST;
  Run runs[] = { RUNS }; const char *names[] = { NAMES }; int count = sizeof runs / sizeof *runs;
  uint64_t want = work(runs[0]);
  for (int round = 0; round < 26; round++) for (int v = 0; v < count; v++) {
    struct timespec a, b; clock_gettime(CLOCK_MONOTONIC_RAW, &a);
    for (int t = 0; t < 2; t++) if (work(runs[v]) != want) { printf("DIFFERENT %s\n", names[v]); return 1; }
    clock_gettime(CLOCK_MONOTONIC_RAW, &b);
    printf("%s %ld\n", names[v], (b.tv_sec - a.tv_sec) * 1000000000 + b.tv_nsec - a.tv_nsec);
  }
}
"""
LIVE = {"loop": 1 << 30 | 1 << 2, "fib_iterative": 1 << 0 | 1 << 17, "nested_loops": 1 << 4, "matrix": 1 << 4, "mandelbrot": 1 << 3 | 1 << 16 | 1 << 17}


def assembly(name, code):
    out = []
    for line in code:
        line = re.sub(r"^(\s*(?:b\.\w+|cbn?z \w+,)) x(\d)$", rf"\1 L{name}_\2", line)
        line = re.sub(r"fmov d(\d+), d(\d+)$", r"mov v\1.16b, v\2.16b", line)
        line = re.sub(r"fmov (d\d+), #0$", r"movi \1, #0", line)
        line = re.sub(r"fmov (d\d+), #([\d.]+)$", lambda m: f"fmov {m[1]}, #{float(m[2])}", line)
        found = re.search(r"copysign d(\d+), d(\d+), d(\d+)", line)
        if found:
            d, a, b = found.groups()
            line = f"  ushr d24, d{b}, #63" + (f"\n  fmov d{d}, d{a}" if a != d else "") + f"\n  sli d{d}, d24, #63"
        out.append(line)
    pairs = [(a, a + 1) for a in range(0, 32, 2)]
    ints = [(a, a + 1) for a in range(2, 18, 2)] + [(20, 21), (22, 23), (24, 25), (26, 27)]
    save = "".join(f"  stp x{a}, x{a + 1}, [sp, #-16]!\n" for a in range(19, 29, 2)) + "".join(f"  stp d{a}, d{a + 1}, [sp, #-16]!\n" for a in range(8, 16, 2))
    restore = "".join(f"  ldp d{a}, d{a + 1}, [sp], #16\n" for a in (14, 12, 10, 8)) + "".join(f"  ldp x{a}, x{a + 1}, [sp], #16\n" for a in (27, 25, 23, 21, 19))
    load = "".join(f"  ldp d{a}, d{b}, [x0, #{8 * a}]\n" for a, b in pairs) + "  add x19, x0, #256\n" + "".join(f"  ldp x{a}, x{b}, [x19, #{8 * a}]\n" for a, b in ints)
    spill = "  str q4, [sp]\n  str q1, [sp, #16]\n" if name.endswith("spilled") else ""
    unspill = "  ldr q4, [sp]\n  ldr q1, [sp, #16]\n" if spill else ""
    exits = "".join(f"L{name}_{e}: mov w28, #{e}\n  b L{name}_out\n" for e in range(1, 5))
    store = "  ldr x0, [sp, #32]\n" + "".join(f"  stp d{a}, d{b}, [x0, #{8 * a}]\n" for a, b in pairs)
    return f".globl _{name}\n.p2align 6\n_{name}:\n{save}  sub sp, sp, #48\n  str x0, [sp, #32]\n{load}{spill}  ldr x1, [x19, #8]\n  ldr x0, [x19]\n.p2align 6\n{NOPS}L{name}_top:\n" + "\n".join(out) + f"\n  b L{name}_top\n{exits}L{name}_out:\n{unspill}{store}  mov w0, w28\n  add sp, sp, #48\n{restore}  ret\n"


def build(block):
    text = (WORK / f"found-{block}.txt").read_text()
    original, best = text.split("original:\n")[1].split("best:\n")
    versions = {"original": original.rstrip("\n").split("\n"), "best": best.rstrip("\n").split("\n")}
    if block in SPILLED:
        spilled = original
        for a, b in SPILLED[block]:
            spilled = spilled.replace(a, b)
        versions = {"spilled": spilled.rstrip("\n").split("\n")} | versions
    extra = WORK / f"by-hand-{block}.txt"
    if extra.exists():
        versions["by_hand"] = extra.read_text().rstrip("\n").split("\n")
    (WORK / f"{block}.s").write_text("".join(assembly(name, code) for name, code in versions.items()))
    source = DRIVER.replace("extern int VERSIONS_LIST;", " ".join(f"extern int {v}(Regs *);" for v in versions))
    source = source.replace("RUNS", ", ".join(versions)).replace("NAMES", ", ".join(f'"{v}"' for v in versions)).replace("LIVE", f"{LIVE[block]}ull").replace("KIND", str(BLOCKS.index(block)))
    (WORK / f"{block}-driver.c").write_text(source)
    subprocess.run(["clang", "-O2", "-o", WORK / f"time-{block}", WORK / f"{block}-driver.c", WORK / f"{block}.s"], check=True)


for block in BLOCKS:
    if not (WORK / f"found-{block}.txt").exists():
        continue
    if sys.argv[2] == "build":
        build(block)
        continue
    times = {}
    for line in subprocess.run([WORK / f"time-{block}"], capture_output=True, text=True).stdout.splitlines():
        name, ns = line.split()
        if name == "DIFFERENT":
            sys.exit(f"{block}: {line}")
        times.setdefault(name, []).append(int(ns) / 1e6)
    times = {name: t[5:] for name, t in times.items()}
    base = sorted(times["original"])[10]
    print(f"{block:14}", " | ".join(f"{v} {sorted(t)[10]:.2f} ms ({min(t):.2f}-{max(t):.2f}) {base / sorted(t)[10]:.2f}x" for v, t in times.items()))
