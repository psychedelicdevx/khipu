import hashlib, os, random, shutil, subprocess, sys, tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from make import PART, Maker

khipu, tried = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
count, start = int(sys.argv[3]), int(sys.argv[4])
kept = os.path.abspath(sys.argv[5])
ODD = [0, 1, 2, 7, 63, 64, 65, 255, 1 << 16, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF]


def samples():
    found = []
    seed = start * 1000
    r = random.Random(start)
    while len(found) < 60:
        seed += 1
        source = Maker(seed).program()
        with tempfile.TemporaryDirectory() as folder:
            open(os.path.join(folder, "main.kp"), "w").write(source)
            open(os.path.join(folder, "part.kp"), "w").write(PART)
            extra = {"KHIPU_KEEP_TRY": "fast", "KHIPU_KEEP_DIE": str(r.randint(2, 60)), "KHIPU_KEEP_DIE_AT": "state"}
            subprocess.run([tried, "--keep", "state", "main.kp"], cwd=folder, env={**os.environ, **extra}, capture_output=True)
            path = os.path.join(folder, "state")
            if os.path.exists(path):
                found.append((source, open(path, "rb").read()))
    return found


def change(r, body, others):
    body = bytearray(body)
    for _ in range(r.choice([1, 1, 1, 2, 4, 12])):
        at = r.randrange(180 if r.random() < 0.97 else 0, len(body))
        how = r.randrange(7)
        if how == 0:
            body[at] ^= 1 << r.randrange(8)
        elif how == 1:
            body[at] = r.randrange(256)
        elif how == 2:
            body[at:at + 4] = r.choice(ODD).to_bytes(4, "little")
        elif how == 3:
            body[at] = r.randrange(23) | r.choice([0, 0x80])
        elif how == 4:
            size, other = r.randrange(1, 40), r.randrange(180, len(body))
            body[at:at + size] = body[other:other + size]
        elif how == 5:
            other = r.choice(others)
            size, place = r.randrange(1, 60), r.randrange(180, len(other))
            body[at:at + size] = other[place:place + size]
        elif r.random() < 0.3:
            del body[at:at + r.randrange(1, 30)]
        else:
            body[at] = (body[at] + r.choice([1, 255])) % 256
    return bytes(body)


def one(job):
    seed, right = job
    r = random.Random(f"{start} {seed} {right}")
    source, state = r.choice(SAMPLES)
    line, rest = state.split(b"\n", 1)
    folder = tempfile.mkdtemp(dir=ROOT)
    here = os.path.realpath(folder).encode()
    rest = bytearray(rest)
    rest[32 + 76:32 + 108] = hashlib.sha256(len(here).to_bytes(8, "little") + here).digest()
    rest = bytes(rest)
    others = [other.split(b"\n", 1)[1][32:] for _, other in r.sample(SAMPLES, 3)]
    if right:
        body = change(r, rest[32:], others)
        made = line + b"\n" + hashlib.sha256(len(body).to_bytes(8, "little") + body).digest() + body
    else:
        made = bytearray(state)
        for _ in range(r.choice([1, 1, 2, 5])):
            made[r.randrange(len(made))] ^= 1 << r.randrange(8)
        if r.random() < 0.2:
            made = made[:r.randrange(len(made))]
    try:
        open(os.path.join(folder, "main.kp"), "w").write(source)
        open(os.path.join(folder, "part.kp"), "w").write(PART)
        path = os.path.join(folder, "state")
        open(path, "wb").write(made)
        try:
            done = subprocess.run([khipu, "--keep", "state", "main.kp"], cwd=folder, capture_output=True, timeout=3)
            code, said = done.returncode, done.stderr
        except subprocess.TimeoutExpired:
            return "went on without an end"
        if code < 0 or b"panicked" in said:
            shutil.copytree(folder, os.path.join(kept, f"{start}-{seed}-{int(right)}"), dirs_exist_ok=True)
            open(os.path.join(kept, f"{start}-{seed}-{int(right)}", "state"), "wb").write(made)
            open(os.path.join(kept, f"{start}-{seed}-{int(right)}", "said"), "wb").write(f"{code}\n".encode() + said[-2000:])
            return f"CRASH {code}"
    finally:
        shutil.rmtree(folder)
    text = said.decode(errors="replace")
    for words in ("is damaged", "does not hold", "was kept by", "belongs to", "was started", "is not as the program left it"):
        if words in text:
            return ("right checksum: " if right else "wrong checksum: ") + words
    return ("right checksum: " if right else "wrong checksum: ") + "went on"


ROOT = tempfile.mkdtemp()
SAMPLES = samples()
sizes = sorted(len(state) for _, state in SAMPLES)
print("samples", len(SAMPLES), "bytes from", sizes[0], "to", sizes[-1], flush=True)
with ThreadPoolExecutor(6) as pool:
    results = Counter(pool.map(one, [(seed, right) for seed in range(count) for right in (False, True)]))
for name, times in results.most_common():
    print(times, name)
