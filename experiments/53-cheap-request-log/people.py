import os, random, statistics, sys, time
from multiprocessing import Pipe, Process

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../52-server-dreams"))
import day


def ask(requests, pipe):
    client = day.Client()
    pipe.send("ready")
    pipe.recv()
    for request in requests:
        client.ask(request)
    pipe.send("done")


class Done(Exception):
    pass


def served(binary, program, requests, connections):
    taken = []

    def watch(pid):
        wires = [wire for turn in sys._getframe(1).f_locals["turns"] for wire in turn]
        random.Random(1).shuffle(wires)
        pipes = []
        for n in range(connections):
            mine, theirs = Pipe()
            Process(target=ask, args=(wires[n::connections], theirs), daemon=True).start()
            pipes.append(mine)
        for pipe in pipes:
            pipe.recv()
        used, start = day.spent(pid), time.time()
        for pipe in pipes:
            pipe.send("go")
        for pipe in pipes:
            pipe.recv()
        taken.extend((len(wires) / (time.time() - start), (day.spent(pid) - used) / len(wires)))
        raise Done

    try:
        day.run(binary, program, requests, 1, watch)
    except Done:
        return taken


def hello(binary, count=20000):
    import check
    check.PLAIN = check.PLAIN.replace("Log.requests(true)", "")
    server = check.Server(binary)
    link = check.connect()
    check.rate(link, 1000, b"/hello")
    used, start = day.spent(server.child.pid), time.time()
    check.rate(link, count, b"/hello")
    taken = count / (time.time() - start), (day.spent(server.child.pid) - used) / count
    server.stop()
    return taken


if __name__ == "__main__":
    rounds, kinds, ways = int(sys.argv[1]), sys.argv[2].split(","), sys.argv[3].split(",")
    draw = random.Random(2)
    sent = {"day": lambda count: day.day(count, 1, False), "notes": lambda count: [day.request("notes", draw, turn) for turn in range(count)]}
    with day.services():
        for kind in kinds:
            for connections, count in ((1, 4000), (16, 16000)):
                if kind == "hello" and connections > 1:
                    continue
                taken = {way: [] for way in ways}
                requests = kind != "hello" and sent[kind](count)
                for turn in range(rounds):
                    for way in ways if turn % 2 == 0 else ways[::-1]:
                        binary, program = os.path.abspath(way.rstrip("-")), "quiet" if way.endswith("-") else "backend"
                        taken[way].append(hello(binary) if kind == "hello" else served(binary, program, requests, connections))
                for way in ways:
                    rate, used = zip(*taken[way])
                    share = 1 - statistics.median(one[1] for one in taken[ways[0]]) / statistics.median(used)
                    print(f"{kind:6} {connections:3} {os.path.basename(way):16} {statistics.median(rate):8.0f} ({min(rate):.0f}-{max(rate):.0f}) a second  {day.show(used)} us  {100 * share:5.1f}%", flush=True)
