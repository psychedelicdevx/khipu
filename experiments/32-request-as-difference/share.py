import re, sys

counts, handler, ceiling = (open(path).read() for path in sys.argv[1:4])
CLOCK, STEP = 0.0135, 0.0031
OUTSIDE = re.compile(r"metrics|receive|send|read_bytes")
number = lambda what, line: float(re.search(what + r"=([\d.]+)", line)[1])

print("mix            request handler outside other-built-ins bytecode ns/instruction bytecode% equal-by-time% best checked")
for line in counts.splitlines():
    mix, by = line.split()[:2]
    timed = [row for row in handler.splitlines() if row.split()[:2] == [mix, "time-bytecode"]]
    kept = [row for row in ceiling.splitlines() if row.split()[0] == mix]
    if by != "route" or not timed or not kept:
        continue
    request, answered = map(float, re.findall(r"([\d.]+) \(", kept[0]))
    natives = {name: float(t) for name, t in re.findall(r"(\S+#?)=([\d.]+)", timed[0])}
    runs = number("natives", line) + number("outside", line)
    whole = request - answered
    outside = sum(t for name, t in natives.items() if OUTSIDE.match(name))
    ours = max(0, sum(natives.values()) - outside - CLOCK * runs)
    code = whole - outside - ours
    equal, same = number("equal", line) / 100, number("natives-equal", line) / 100
    free = equal * code + same * ours
    checked = free - equal * number("instructions", line) * STEP
    print(f"{mix:14} {request:6.2f} {whole:7.2f} {outside:7.2f} {ours:7.2f} {code:12.2f} {1e3 * code / number('instructions', line):9.1f} {100 * code / request:12.0f} {100 * free / request:12.0f} {request / (request - free):9.2f}x {request / (request - checked):.2f}x")
