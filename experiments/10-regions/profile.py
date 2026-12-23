import collections, os, re, subprocess, sys, tempfile, time

BINARY, WHAT = os.path.abspath(sys.argv[1]), sys.argv[2]
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = tempfile.mkdtemp()
IDLE = re.compile(r"psynch|kevent|semaphore|__ulock|workq|mach_msg|accept|poll|__select|nanosleep|thread_start|usleep|read_nocancel")
GROUPS = [
    ("allocator", re.compile(r"libsystem_malloc|xzm|malloc|_free|rust_alloc|rdl_")),
    ("collector", re.compile(r"\bgc::|khipu.*gc.*(track|collect|retain|alive)|Tracked")),
    ("dropping", re.compile(r"drop_glue|drop_in_place|drop_slow|Drop")),
    ("copying memory", re.compile(r"libsystem_platform|memmove|memcpy|bzero")),
    ("kernel", re.compile(r"libsystem_kernel")),
]

if WHAT.startswith("/"):
    env = {**os.environ, "PORT": "18430"}
    process = subprocess.Popen([BINARY, "benchmarks/http/server.kp"], cwd=ROOT, env=env)
    time.sleep(0.5)
    load = subprocess.Popen(["wrk", "-t2", "-c32", "-d6s", f"http://127.0.0.1:18430{WHAT}"], stdout=subprocess.DEVNULL)
else:
    source = open(f"{ROOT}/benchmarks/{WHAT}.kp").read()
    path = f"{OUT}/program.kp"
    open(path, "w").write(re.sub(r"^let N = \d+", f"let N = {sys.argv[3]}", source, count=1, flags=re.M))
    process = subprocess.Popen([BINARY, path], env={**os.environ, "NO_NATIVE": "1"}, stdout=subprocess.DEVNULL)
    load = None
time.sleep(0.5)
subprocess.run(["sample", str(process.pid), "4", "1", "-file", f"{OUT}/s.txt"], capture_output=True)
if load:
    load.wait()
process.terminate()
text = open(f"{OUT}/s.txt").read()
top = text.split("Sort by top of stack")[1].split("Binary Images")[0]
seen, names = collections.Counter(), collections.Counter()
for line in top.splitlines()[1:]:
    found = re.match(r"\s+(.*?)\s{2,}(\d+)$", line)
    if not found or IDLE.search(found[1]):
        continue
    group = next((name for name, pattern in GROUPS if pattern.search(found[1])), "everything else")
    seen[group] += int(found[2])
    names[found[1]] += int(found[2])
whole = sum(seen.values())
print(WHAT, f"{whole} samples: " + ", ".join(f"{name} {100 * n / whole:.1f}%" for name, n in seen.most_common()))
for name, n in names.most_common(int(os.environ.get("TOP", 14))):
    print(f"   {100 * n / whole:5.1f}%  {name[:110]}")
