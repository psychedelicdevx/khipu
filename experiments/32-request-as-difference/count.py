import os, subprocess, sys

from mixes import MIXES, Server, requests

binary, plain, compare, folder = map(os.path.abspath, sys.argv[1:5])
for mix in sys.argv[5:] or MIXES:
    out = os.path.join(folder, mix + ".trace")
    wanted = requests(mix, 400)
    with Server(binary, mix, KHIPU_TRACE="trace", KHIPU_TRACE_OUT=out, KHIPU_WORKERS="1") as server:
        traced = server.send(wanted)
    with Server(plain, mix) as server:
        assert server.send(wanted) == traced, mix
    report = subprocess.run([compare, out, "10" if mix == "web-read" else "0", "by"], capture_output=True, text=True, check=True).stdout
    open(os.path.join(folder, mix + ".txt"), "w").write(report)
    for line in report.splitlines()[:2]:
        print(f"{mix:14} {line}", flush=True)
