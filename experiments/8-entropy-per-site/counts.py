import sys
from pathlib import Path

from table import hot, kind, load, loose, merge, share

files = sorted(Path(sys.argv[1]).glob("*.jsonl"))
read = lambda group, phases: {f.stem: load(f, phases) for f in files if f.stem.startswith(group + "-")}
tests = merge(read("test", (1, 2)).values())
groups = {group: read(group, (0,)) for group in ("example", "bench", "server", "docs")}
programs = merge(sites for runs in groups.values() for sites in runs.values())

for name, runs in {"tests": {"tests": tests}, **groups}.items():
    pairs = [pair for sites in runs.values() for pair in sites.items()]
    ran = sum(s.count for _, s in pairs)
    top = sum(s.count for k, s in pairs if k[1] == "<top>")
    params = [k for k, _ in pairs if kind(k) == "param"]
    print(f"{name}: {len(pairs)} sites, {sum(len(s.types) > 1 for _, s in pairs)} with several types, {sum(s.bits(False) >= 1 for _, s in pairs)} of one bit or more, "
          f"{sum(s.bits(False) >= 2 for _, s in pairs)} of two; {share(top, ran)} at the top level; {sum(k[3].endswith(': untyped') for k in params)} of {len(params)} parameters untyped")

busy = [(name, k, s) for name, sites in groups["bench"].items() for k, s in hot(sites)]
print("hot in every benchmark, one bit of value or more:", {n: f"{sum(s.bits(True) >= 1 for m, _, s in busy if m == n)} of {sum(m == n for m, *_ in busy)}" for n in groups["bench"]})
others = [(name, k, s) for name, k, s in busy if kind(k) != "call"]
print(f"hot, not calls: {len(others)}, with one value: {[(n, *k[1:]) for n, k, s in others if len(s.values) == 1]}")
print("entropy of the sites past 4096 values, lowest:", min(s.bits(True) for runs in groups.values() for sites in runs.values() for s in sites.values() if s.rest))

constant = [(s, programs[k]) for k, s in tests.items() if len(s.values) == 1 and s.count >= 2 and kind(k) != "call" and k in programs]
wrong = sum(met.count - sum(met.values[v] for v in s.values) for s, met in constant)
print(f"one value under the tests: {len(constant)}, the same in the programs: {sum(set(met.values) == set(s.values) for s, met in constant)}, executions with another: {share(wrong, sum(met.count for _, met in constant))}")

declared = [k for k in programs if k in tests and kind(k) == "param" and k[3].split(": ")[1] in ("number", "string", "bool", "bytes", "Request", "Response", "channel")]
missed = [k for k in declared if {loose(t) for t in programs[k].types} - {loose(t) for t in tests[k].types}]
print(f"parameters with a concrete type, tested and used: {len(declared)}, with a type the tests never saw: {len(missed)}")
