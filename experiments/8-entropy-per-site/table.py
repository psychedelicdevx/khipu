import json, sys
from collections import Counter, defaultdict
from math import log2
from pathlib import Path

CLASSES = ["call", "field", "param", "binary", "loop"]


class Site:
    def __init__(self):
        self.types, self.values, self.rest = Counter(), Counter(), []

    def add(self, row):
        self.types.update(dict(row["types"]))
        self.values.update(dict(row["values"]))
        self.rest += row["rest"]

    @property
    def count(self):
        return self.types.total()

    def bits(self, values):
        counts = list(self.values.values()) + self.rest if values else self.types.values()
        return abs(sum(n / self.count * log2(n / self.count) for n in counts))


def load(path, phases):
    sites = defaultdict(Site)
    for line in path.open():
        row = json.loads(line)
        top = row["path"] == "<top>"
        if row["phase"] not in phases or row["path"].startswith("test ") or top and (row["file"] == "prelude" or row["phase"]):
            continue
        sites[row["file"], row["path"], row["line"], row["site"]].add(row)
    return sites


def merge(many):
    merged = defaultdict(Site)
    for sites in many:
        for key, site in sites.items():
            merged[key].types += site.types
            merged[key].values += site.values
            merged[key].rest += site.rest
    return merged


def kind(key):
    return key[3].split()[0]


def hot(sites):
    left, found = 0.9 * sum(s.count for s in sites.values()), []
    for key, site in sorted(sites.items(), key=lambda item: -item[1].count):
        if left <= 0:
            break
        found.append((key, site))
        left -= site.count
    return found


def share(part, whole):
    return f"{100 * part / whole:.1f}%" if whole else "-"


def entropy(title, programs):
    everything = [(key, site) for sites in programs.values() for key, site in sites.items()]
    warm = [pair for sites in programs.values() for pair in hot(sites)]
    print(f"\n{title}\n| sites | number | types <1 bit | types <2 bits | with parameter values <1 | <2 | all values <1 | <2 |\n|---|---|---|---|---|---|---|---|")
    rows = [("all", everything), ("run 16 times or more", [p for p in everything if p[1].count >= 16]), ("hot", warm), ("hot, 16 or more", [p for p in warm if p[1].count >= 16])]
    rows += [(f"{name}, 16 or more", [p for p in everything if p[1].count >= 16 and kind(p[0]) == name]) for name in CLASSES]
    for name, pairs in rows:
        cells = []
        for wants in (lambda k: False, lambda k: kind(k) == "param", lambda k: True):
            bits = [site.bits(wants(key)) for key, site in pairs]
            cells += [share(sum(b < limit for b in bits), len(bits)) for limit in (1, 2)]
        print(f"| {name} | {len(pairs)} | {' | '.join(cells)} |")
    ran = sum(site.count for _, site in everything)
    under = [share(sum(s.count for k, s in everything if s.bits(wants(k)) < 1), ran) for wants in (lambda k: False, lambda k: kind(k) == "param", lambda k: True)]
    print(f"{ran} executions; at sites under one bit of types, with parameter values, of all values: {', '.join(under)}; {sum(bool(s.rest) for _, s in everything)} sites met more than 4096 values")


def loose(label):
    return label.split("\t")[0]


def misses(sites, profile, strict=False):
    whole = unseen = other = bad = 0
    name = str if strict else loose
    for key, site in sites.items():
        whole += site.count
        if key not in profile:
            unseen += site.count
            bad += 1
            continue
        known = {name(t) for t in profile[key].types}
        wrong = sum(n for t, n in site.types.items() if name(t) not in known)
        other += wrong
        bad += wrong > 0
    return whole, unseen, other, bad


def row(name, sites, profiles):
    cells = []
    for profile, strict in profiles:
        whole, unseen, other, bad = misses(sites, profile, strict)
        cells += [share(bad, len(sites)), share(unseen + other, whole), share(other, whole - unseen)]
    print(f"| {name} | {len(sites)} | {sum(s.count for s in sites.values())} | {' | '.join(cells)} |")


def together(name, runs, against):
    joined = {(n, *k): s for n, r in runs.items() for k, s in r.items()}
    row(f"**{name}, together**", joined, [({(n, *k): s for n in runs for k, s in (p[n] if n in p else p).items() if (n, *k) in joined}, strict) for p, strict in against])


def head(title, columns):
    print(f"\n{title}\n| program | sites | executions |" + " by site | by execution | at reached |" * columns + "\n|" + "---|" * (3 + 3 * columns))


def library(sites):
    return {key: site for key, site in sites.items() if key[0] == "prelude"}


def main(folder):
    files = sorted(Path(folder).glob("*.jsonl"))
    read = lambda group, phases: {f.stem: load(f, phases) for f in files if f.stem.startswith(group + "-")}
    profile = merge(read("test", (1, 2)).values())
    command = merge(read("test", (0, 1, 2)).values())
    doctests = read("doctest", (1, 2))
    wider = merge([profile, *doctests.values()])
    groups = {group: read(group, (0,)) for group in ("example", "bench", "server", "docs")}
    entropy("Under the tests", {"tests": profile})
    for group, runs in groups.items():
        entropy(f"Programs: {group}", runs)
    head("Misses against the tests, the tests with the same callee, the whole command", 3)
    against = [(profile, False), (profile, True), (command, False)]
    for group, runs in groups.items():
        if group != "docs":
            for name, sites in runs.items():
                row(name, sites, against)
            together(group, runs, against)
    head("Pages of the documentation that have tests, their own code, against those tests", 2)
    own = {n: {k: s for k, s in groups["docs"][n].items() if k[0] != "prelude"} for n in (d.replace("doctest", "docs", 1) for d in doctests)}
    together("documentation", {n: r for n, r in own.items() if r}, [(wider, False), (wider, True)])
    head("Standard library sites only, against the library's tests, the same with the same callee, and every other program", 3)
    programs = {name: library(sites) for runs in groups.values() for name, sites in runs.items()}
    everyone = merge(programs.values())
    others = {name: merge(s for n, s in programs.items() if n != name) for name in programs}
    for group, runs in groups.items():
        runs = {n: programs[n] for n in runs if programs[n]}
        if group != "docs":
            for name, sites in runs.items():
                row(name, sites, [(profile, False), (profile, True), (others[name], False)])
        together(group, runs, [(profile, False), (profile, True), (others, False)])
    print("\nParameters the tests reached: executions, with a type the tests never saw, with a value they never saw")
    for group, runs in groups.items():
        pairs = [(site, profile[key]) for sites in runs.values() for key, site in sites.items() if kind(key) == "param" and key in profile]
        ran = sum(site.count for site, _ in pairs)
        types = sum(n for site, known in pairs for t, n in site.types.items() if t not in known.types)
        values = sum(sum(site.rest) + sum(n for v, n in site.values.items() if v not in known.values) for site, known in pairs)
        print(f"{group}: {ran}, {share(types, ran)}, {share(values, ran)}")
    print(f"\nLibrary sites the tests reached: {len(library(profile))}, the programs: {len(everyone)}, both: {len(library(profile).keys() & everyone.keys())}")
    print("\nTypes the tests never saw, at sites they reached")
    for key, site in sorted(merge(s for runs in groups.values() for s in runs.values()).items(), key=lambda item: -item[1].count):
        if key in profile:
            known = {loose(t) for t in profile[key].types}
            new = {t: n for t, n in site.types.items() if loose(t) not in known}
            if new:
                print(f"{key[1]} line {key[2]} {key[3]}: {sum(new.values())} of {site.count}, {list(new)[:4]}, tests saw {sorted(known)}")
    print("\nSites over one bit of types, 16 executions or more")
    for name, sites in {"tests": profile, **{n: s for runs in groups.values() for n, s in runs.items()}}.items():
        for key, site in sorted(sites.items(), key=lambda item: -item[1].count):
            if site.count >= 16 and site.bits(False) >= 1:
                print(f"{name}: {key[0]} {key[1]} line {key[2]} {key[3]}: {site.bits(False):.2f} bits, {site.count} times, {site.types.most_common(4)}")


if __name__ == "__main__":
    main(sys.argv[1])
