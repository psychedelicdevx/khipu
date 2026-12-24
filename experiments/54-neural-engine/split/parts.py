import os
import subprocess
import sys

khipu, runs, program, workers = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4:]
FIELDS = ("times", "instructions", "cycles", "user", "system", "energy", "wall")


def once(count):
    environment = os.environ | {"KHIPU_SPENT": "1", "KHIPU_WORKERS": count}
    lines = subprocess.run([khipu, program], capture_output=True, text=True, env=environment).stderr.splitlines()
    return {name: list(map(float, numbers)) for name, *numbers in (line.split(";") for line in lines if line.count(";") == 7)}


for count in workers:
    samples = [once(count) for _ in range(runs)]
    print(f"{count} workers, for each of 100,000 tasks: times, instructions, µs on a core, µJ, µs of wall time over all threads")
    for name in samples[0]:
        rows = [sample[name] for sample in samples]
        middle = {field: sorted(row[at] for row in rows)[runs // 2] for at, field in enumerate(FIELDS)}
        cost = {field: sorted(sample["mark"][at] / sample["mark"][0] for sample in samples)[runs // 2] for at, field in enumerate(FIELDS)}
        net = lambda field: (middle[field] - middle["times"] * cost[field]) / 100000
        if middle["times"] and name != "mark":
            print(f"  {name:28} {middle['times'] / 100000:6.3f} {net('instructions'):9.0f} {(net('user') + net('system')) * 1000:8.3f} {net('energy') * 1000:8.2f} {net('wall') * 1000:8.3f}")
    print(f"  one mark: {cost['instructions']:.0f} instructions, {(cost['user'] + cost['system']) * 1000:.3f} µs", flush=True)
