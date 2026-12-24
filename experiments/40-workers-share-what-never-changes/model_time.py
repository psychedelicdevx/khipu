"""model_time.py <rounds> <folder>: the versions of the interpreter that model.py built, in turn."""

import os
import statistics
import subprocess
import sys

rounds, folder = int(sys.argv[1]), sys.argv[2]
versions = ["plain", "atomic", "marked", "lazy"]
ratios = {version: [] for version in versions}
for program in ["mixed_list", "record_fields", "records_made", "calls", "tree", "arithmetic"]:
    times, answers = {version: [] for version in versions}, set()
    for at in range(rounds + 1):
        for version in versions[at % 4 :] + versions[: at % 4]:
            command = [os.path.join(folder, version), "x", program]
            answer, time = subprocess.run(command, capture_output=True, text=True, check=True).stdout.split()
            answers.add(answer)
            if at > 0:
                times[version].append(float(time))
    assert len(answers) == 1
    base = statistics.median(times["plain"])
    for version, values in times.items():
        middle = statistics.median(values)
        if program != "arithmetic":
            ratios[version].append(middle / base)
        print(f"{program:14} {version:8} {middle:7.1f} ms ({min(values):.1f}-{max(values):.1f}) {middle / base:.3f}", flush=True)
for version, values in ratios.items():
    print(f"{version:8} median {statistics.median(values):.3f}, worst {max(values):.3f}")
