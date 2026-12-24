import os, statistics, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../52-server-dreams"))
import day
rounds, connections, ways = int(sys.argv[1]), [int(n) for n in sys.argv[2].split(",")], sys.argv[3].split(",")
with day.services():
    requests = day.day(3000, 1, False)
    for many in connections:
        taken = {way: [] for way in ways}
        for turn in range(rounds):
            for way in ways if turn % 2 == 0 else ways[::-1]:
                program, _, rest = way.partition(":")
                binary, off = (program[:-1], True) if program.endswith("-") else (program, False)
                for name in ("KHIPU_WAY", "KHIPU_MOST", "KHIPU_CUT"):
                    os.environ.pop(name, None)
                os.environ.update(pair.split("=") for pair in rest.split(":") if pair)
                taken[way].append(day.run(os.path.abspath(binary), "quiet" if off else "backend", requests, many)[0])
        off = statistics.median(taken[ways[0]])
        for way in ways:
            middle = statistics.median(taken[way])
            print(f"{many:3} {way:32} {day.show(taken[way])} us  log {100 * (1 - off / middle):5.1f}%", flush=True)
