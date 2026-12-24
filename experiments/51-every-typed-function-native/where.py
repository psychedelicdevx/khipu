"""where.py <khipu, built with line tables> [program...]

Run from the root of the repository, on a Mac with Xcode. Samples each program with xctrace, which gives the
inlined calls and lines of every sample, and counts them twice: by what the processor was doing, and by the
kind of instruction of the bytecode it was doing it for."""

import collections
import os
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as Tree

E = "experiments/"
PROGRAMS = {
    "page": ("43-builtins-read-in-place", "range(140)", "range(2000)"),
    "slugs": ("43-builtins-read-in-place", "range(100000)", "range(2000000)"),
    "table": ("43-builtins-read-in-place", "range(14)", "range(250)"),
    "words": ("28-eight-byte-values", "range(500)", "range(6000)"),
    "json": ("28-eight-byte-values", "range(120)", "range(1500)"),
    "inventory": ("28-eight-byte-values", "range(1000)", "range(12000)"),
    "tree": ("28-eight-byte-values", "range(60)", "range(700)"),
    "handler": ("51-every-typed-function-native", "range(100000)", "range(1500000)"),
}
KINDS = {
    "calls": "Call CallGlobal CallGlobalLocal Invoke Return ReturnLocal ReturnBinary enter call_at",
    "fields": "GetField GetLocalField GetGlobalField SetField",
    "stepping and indexing": "IterInit ForNext Index IndexLocals SetIndex",
    "comparing": "Less LessEqual Greater GreaterEqual Equal NotEqual Not CheckBool Test jump_unless jump_unless_const",
    "arithmetic": "Add Sub Mul Div Rem Negate AddConst SubConst BinaryLocals LocalAddConst LocalSubConst numbers numbers_const update",
    "making": "List Record MakeStruct Closure MakeCell TextStart TextConst TextLocal TextValue",
    "native loops": "Loop",
}


def kind_of_line():
    kinds = {name: kind for kind, names in KINDS.items() for name in names.split()}
    lines, current, inside = {}, "moving", False
    with open(os.environ.get("VM", "src/vm.rs")) as file:
        for number, line in enumerate(file, 1):
            inside |= "fn execute" in line
            if not inside:
                continue
            if line.startswith("    }"):
                break
            found = re.match(r" {12}macro_rules! (\w+)", line) or re.match(r" {20}(?:code @ \()?Code::(\w+)", line)
            if found:
                name = found[1]
                current = kinds.get(name, "comparing" if name.startswith(("JumpUnless", "JumpIf")) else "arithmetic" if name.startswith("Update") else "moving")
            elif re.match(r" {16}match op_code \{", line) or "let op_code" in line:
                current = "dispatch"
            lines[number] = current
    return lines


def doing(frames):
    names = " ".join(name for name, *_ in frames)
    files = {file for _, file, _ in frames}
    outside = files & {"stdlib.rs", "http.rs", "metrics.rs", "record.rs"} or re.search(r"value\w*(push|len|keys|range|print)Cs|Native.*call|serde", names)
    if re.search(r"malloc|_free|realloc|calloc|xzm|nanov2|tiny_|szone|madvise|bzero", names):
        return "allocator, in built-ins" if outside else "allocator"
    if "gc.rs" in files:
        return "collector"
    if outside:
        return "built-ins"
    if re.search(r"drop_in_place|drop_slow|inc_strong|dec_strong|drop_glue", names):
        return "counting and dropping"
    return "interpreter"


def lines_of(binary, load, addresses):
    asked = [hex(address) for address in sorted(addresses)]
    text = subprocess.run(["atos", "-i", "-o", binary, "-l", load, *asked], capture_output=True, text=True, check=True).stdout
    found = {}
    for address, block in zip(asked, text.strip().split("\n\n")):
        found[int(address, 16)] = int(re.search(r":(\d+)\)$", block.strip().splitlines()[-1])[1])
    return found


def samples(trace, binary):
    text = subprocess.run(["xctrace", "export", "--input", trace, "--xpath", '/trace-toc/run/data/table[@schema="time-profile"]'], capture_output=True, check=True).stdout
    root, known = Tree.fromstring(text), {}
    for element in root.iter():
        if "id" in element.attrib:
            known[element.tag, element.attrib["id"]] = element
    real = lambda element: known[element.tag, element.attrib["ref"]] if element is not None and "ref" in element.attrib else element
    load = next(element.attrib["load-addr"] for element in root.iter("binary") if element.attrib.get("name") == os.path.basename(binary))
    pc = lambda frame: int(frame.attrib["addr"], 16) & ~3
    lines = lines_of(binary, load, {pc(frame) for frame in root.iter("frame") if "Vm7execute" in frame.attrib.get("name", "")})
    for row in root.iter("row"):
        stack = real(row.find("tagged-backtrace"))
        if stack is None:
            continue
        stack = real(stack.find("backtrace")) if stack.find("backtrace") is not None else stack
        frames = []
        for frame in map(real, stack.iter("frame")):
            source = real(frame.find("source"))
            path = real(source.find("path")) if source is not None else None
            frames.append((frame.attrib["name"], os.path.basename(path.text) if path is not None else "", lines.get(pc(frame), 0)))
        yield frames


def main():
    lines = kind_of_line()
    folder = tempfile.mkdtemp()
    for name in sys.argv[2:] or PROGRAMS:
        where, few, many = PROGRAMS[name]
        with open(f"{E}{where}/{name}.kp") as file:
            source = file.read()
        assert source.count(few) == 1
        with open(f"{folder}/{name}.kp", "w") as file:
            file.write(source.replace(few, many))
        trace = f"{folder}/{name}.trace"
        subprocess.run(["xctrace", "record", "--template", "Time Profiler", "--time-limit", "2500ms", "--output", trace, "--launch", "--", os.path.abspath(sys.argv[1]), f"{folder}/{name}.kp"], capture_output=True)
        actions, kinds, symbols, whole = collections.Counter(), collections.Counter(), collections.Counter(), 0
        for frames in samples(trace, os.path.abspath(sys.argv[1])):
            at = next((at for at, (symbol, *_) in enumerate(frames) if "Vm7execute" in symbol), None)
            if at is None:
                continue
            whole += 1
            action = doing(frames[:at])
            actions[action] += 1
            kind = lines.get(frames[at][2], "no line")
            symbols[action, kind, frames[0][0][-60:], frames[0][1], frames[at][2]] += 1
            kinds["built-ins" if action in ("built-ins", "allocator, in built-ins") else kind] += 1
        share = lambda counts: ", ".join(f"{key} {100 * count / whole:.0f}%" for key, count in counts.most_common())
        print(f"{name}, {whole} samples\n  doing: {share(actions)}\n  for: {share(kinds)}", flush=True)
        for key, count in symbols.most_common(int(os.environ.get("TOP", "0"))):
            print(f"    {100 * count / whole:5.1f}% {key}")


if __name__ == "__main__":
    main()
