"""counts.py <khipu that counts> [program...]

Run from the root of the repository. The build is made with counts.patch and COUNTS=9: it writes the bytecode and how
often each instruction counted a value up. Each value is followed to the instruction that takes it off the stack."""

import collections
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).parent
EIGHT = {name: HERE.parent / folder / f"{name}.kp" for folder, names in {
    "43-builtins-read-in-place": ["page", "slugs", "table"],
    "28-eight-byte-values": ["words", "json", "inventory", "tree"],
    "55-four-faults-of-the-interpreter": ["handler"],
}.items() for name in names}
LOADS = "Constant GetLocal GetCell GetCaptured GetGlobal GetLocalField GetGlobalField IndexLocals Index GetField".split()
READS = "Add Sub Mul Div Rem Less LessEqual Greater GreaterEqual Equal NotEqual Index GetField TextValue TextAdd AddConst SubConst Pop".split()
CALLS = "CallGlobal CallGlobalLocal Call Invoke".split()
CHANGES = CALLS + "SetLocal SetCell SetCaptured SetGlobal SetIndex SetField JoinLocal JoinGlobal UpdateLocal UpdateGlobal Import".split()
ENDS = "Jump PopJump Return ReturnLocal ReturnBinary ForNext Loop Test MatchFail".split()


def effect(name, numbers, shapes):
    """How many values an instruction takes and how many it puts."""
    if name in ("Constant", "None", "True", "False", "GetLocal", "GetCell", "GetCaptured", "GetGlobal", "GetLocalField", "GetGlobalField",
                "IndexLocals", "BinaryLocals", "LocalAddConst", "LocalSubConst", "TextStart", "Closure", "MakeEnumDef", "Import", "CallGlobalLocal"):
        return 0, 1
    if name in ("Add", "Sub", "Mul", "Div", "Rem", "Less", "LessEqual", "Greater", "GreaterEqual", "Equal", "NotEqual", "Index", "TextAdd"):
        return 2, 1
    if name in ("AddConst", "SubConst", "Negate", "Not", "GetField", "TextFrom", "IterInit"):
        return 1, 1
    if name == "TextValue":
        return 1, 0
    if name in ("SetLocal", "SetCell", "SetCaptured", "SetGlobal", "DefineGlobal", "UpdateLocal", "UpdateGlobal", "Pop", "JumpIfFalse"):
        return 1, 0
    if name.startswith("JumpUnless"):
        return (0 if "Local" in name else 1 if name.endswith("Const") else 2), 0
    if name in ("SetIndex", "SetField"):
        return 3 if name == "SetIndex" else 2, 0
    if name == "CallGlobal":
        return numbers[1], 1
    if name in ("Call", "Invoke"):
        return numbers[-1] + 1, 1
    if name == "List":
        return numbers[0], 1
    if name in ("TextConst", "TextLocal", "MoveLocal", "UpdateLocalConst", "UpdateLocalWithLocal", "UpdateGlobalConst", "UpdateGlobalWithGlobal", "CheckBool"):
        return 0, 0
    return None


def fate(code, at, native):
    """What becomes of the value that the instruction at a place has put on the stack."""
    above, changed = 0, False
    for ip in range(at + 1, len(code)):
        name, numbers = code[ip]
        if name in ENDS:
            return "kept"
        found = effect(name, numbers, None)
        if found is None:
            return "kept"
        takes, puts = found
        if takes > above:
            if name in CALLS:
                return "read by a built-in" if ip in native and not changed else "given to a function"
            if name.startswith("JumpUnless") or name in READS or name in ("SetIndex", "SetField") and above > 0:
                return "read after a change" if changed else "read and dropped"
            return "kept"
        changed |= name in CHANGES
        above += puts - takes
    return "kept"


def main():
    for program in sys.argv[2:] or EIGHT:
        text = subprocess.run([sys.argv[1], EIGHT[program]], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, check=True).stderr
        text = text.split("START\n")[-1]
        codes, names, ups, native = collections.defaultdict(list), {}, [], collections.defaultdict(set)
        for proto, name, _, code in re.findall(r"CODE (\d+)\t(.*)\t(\d+)\t(.*)", text):
            names[proto] = name or "script"
            codes[proto].append((re.match(r"\w+", code)[0], [int(n) for n in re.findall(r"\d+", code)]))
        for proto, ip, kind, count in re.findall(r"UP (\d+)\t(\d+)\t(.*)\t(\d+)", text):
            if kind == "native":
                native[proto].add(int(ip))
            else:
                ups.append((int(count), proto, int(ip), kind))
        fates, places = collections.Counter(), []
        for count, proto, ip, kind in ups:
            if proto not in codes or ip >= len(codes[proto]):
                fates["elsewhere"] += count
                continue
            name = codes[proto][ip][0]
            if name in LOADS and "::" not in kind:
                what = fate(codes[proto], ip, native[proto])
            else:
                what = "the function called" if "Closure" in kind else "item of a for" if name == "ForNext" else "kept"
            fates[what] += count
            places.append((count, names[proto], ip, " ".join([name, *map(str, codes[proto][ip][1])]), kind, what))
        whole = sum(fates.values())
        print(f"{program}: {whole / 1e6:.2f} million; " + ", ".join(f"{what} {100 * count / whole:.0f}%" for what, count in fates.most_common()))
        for count, *place in sorted(places, reverse=True)[:12]:
            print(f"  {count:9}", *place, sep="  ")


if __name__ == "__main__":
    main()
