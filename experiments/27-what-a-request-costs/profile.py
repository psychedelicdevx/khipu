import collections, ctypes, os, re, struct, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PORT = os.environ.get("PORT", "18528")
WAITING = re.compile(r"psynch|kevent|semaphore|__ulock|workq|mach_msg|__select|thread_start")
binary, route = os.path.abspath(sys.argv[1]), sys.argv[2]
libc = ctypes.CDLL(None)


def counts(pid):
    raw = ctypes.create_string_buffer(96)
    assert libc.proc_pidinfo(pid, 4, ctypes.c_uint64(0), raw, 96) == 96
    numbers = struct.unpack("6Q12i", raw.raw)
    return numbers[12:15]


out = tempfile.mkdtemp() + "/sample.txt"
server = subprocess.Popen([binary, "benchmarks/http/server.kp"], cwd=ROOT, env={**os.environ, "PORT": PORT}, stdout=subprocess.DEVNULL)
try:
    time.sleep(0.4)
    before = counts(server.pid)
    counted = subprocess.run(["wrk", "-t2", "-c32", "-d2s", f"http://127.0.0.1:{PORT}{route}"], capture_output=True, text=True).stdout
    done = int(re.search(r"(\d+) requests in", counted)[1])
    for name, first, last in zip(["mach calls", "unix calls", "switches"], before, counts(server.pid)):
        print(f"{route} {name} per request {(last - first) / done:.2f}")
    load = subprocess.Popen(["wrk", "-t2", "-c32", "-d6s", f"http://127.0.0.1:{PORT}{route}"], stdout=subprocess.DEVNULL)
    time.sleep(0.5)
    subprocess.run(["sample", str(server.pid), "4", "1", "-mayDie", "-file", out], capture_output=True)
    load.wait()
finally:
    server.terminate()
    server.wait()
text = open(out).read()
top = text.split("Sort by top of stack")[1].split("Binary Images")[0]
names = collections.Counter()
for line in top.splitlines()[1:]:
    found = re.match(r"\s+(.*?)\s{2,}(\d+)$", line)
    if found and not WAITING.search(found[1]):
        names[found[1]] += int(found[2])
whole = sum(names.values())
print(route, whole, "samples not waiting")
for name, n in names.most_common(int(os.environ.get("TOP", 25))):
    print(f"   {100 * n / whole:5.1f}%  {name[:120]}")
print("whole report:", out)
