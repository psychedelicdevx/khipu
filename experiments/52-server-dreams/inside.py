import collections, os, statistics, sys, tempfile

import day

binary, rounds, count = os.path.abspath(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
CLOCK = 13.5
requests = day.day(count, 1, False)
with day.services():
    calls = {}
    for program in ("backend", "floor"):
        bytecode, natives, times = [], None, collections.defaultdict(list)
        for _ in range(rounds):
            with tempfile.NamedTemporaryFile() as out:
                os.environ.update(KHIPU_TRACE="time", KHIPU_TRACE_OUT=out.name, KHIPU_WORKERS="1")
                day.run(binary, program, requests, 1)
                rows = [line.split("\t") for line in open(out.name).read().splitlines()][2 * day.USERS :]
            assert count - len(rows) < 100
            total, seen, spent = 0, collections.Counter(), collections.Counter()
            own = []
            for row in rows:
                inside = 0
                for cell in row[2:]:
                    name, rest = cell.split("=")
                    nanos, times_called = map(int, rest.split("/"))
                    inside += nanos + CLOCK * times_called
                    seen[name] += times_called
                    spent[name] += nanos - CLOCK * times_called
                own.append(int(row[1]) - inside)
            own.sort()
            bytecode.append(statistics.fmean(own[: len(rows) * 98 // 100]) / 1e3)
            natives = seen
            for name in spent:
                times[name].append(spent[name] / len(rows) / 1e3)
        calls[program] = natives
        print(f"{program:8} bytecode {day.show(bytecode)} us a request ({statistics.median(bytecode):.2f})")
        for name in sorted(times, key=lambda name: -statistics.median(times[name])):
            print(f"    {name:20} {natives[name]:6} calls {statistics.median(times[name]):8.3f} us a request")
    for name in sorted(set(calls["backend"]) | set(calls["floor"])):
        if calls["backend"][name] != calls["floor"][name]:
            print(f"differs: {name:20} backend {calls['backend'][name]:6} floor {calls['floor'][name]:6}")
