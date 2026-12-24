import os, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from make import PART, Maker

plain, tried = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
first, last = int(sys.argv[3]), int(sys.argv[4])


def run(command, folder, extra=None):
    limit = 10 if extra else 60
    try:
        done = subprocess.run(command, cwd=folder, env={**os.environ, **(extra or {})}, capture_output=True, timeout=limit)
    except subprocess.TimeoutExpired as late:
        done = subprocess.CompletedProcess(command, -9 if extra else "no end", late.stdout or b"", late.stderr or b"")
    added = os.path.join(folder, "added.txt")
    text = open(added, "rb").read() if os.path.exists(added) else b""
    return done.returncode, done.stdout, done.stderr, text


def one(seed):
    source = Maker(seed).program()
    kills, bad = 0, []
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "main.kp")
        open(path, "w").write(source)
        open(os.path.join(folder, "part.kp"), "w").write(PART)
        expected = run([plain, "main.kp"], folder)
        for how in ("slow", "fast"):
            for place, count in (("file", 3), ("state", 2), ("added", 3)):
                if place == "added" and not expected[3] or how == "slow" and "60000" in source:
                    continue
                for name in ("added.txt", "state", "state.khipu-new"):
                    if os.path.exists(os.path.join(folder, name)):
                        os.remove(os.path.join(folder, name))
                extra = {"KHIPU_KEEP_TRY": how, "KHIPU_KEEP_DIE": str(count), "KHIPU_KEEP_DIE_AT": place}
                turns, end = 0, time.time() + 15
                while turns < 30000:
                    if time.time() > end:
                        extra = {}
                    turns += 1
                    got = run([tried, "--keep", "state", "main.kp"], folder, extra)
                    if got[0] != -9:
                        break
                    kills += 1
                    if not expected[3].startswith(got[3]):
                        break
                got = (got[0], got[1], b"\n".join(line for line in got[2].split(b"\n") if b"after its end" not in line), got[3])
                left = [name for name in ("state.khipu-new",) if os.path.exists(os.path.join(folder, name))]
                if got != expected or left:
                    bad.append((seed, how, place, turns, got, expected, left))
    return seed, kills, bad


with ThreadPoolExecutor(4) as pool:
    kills = wrong = 0
    for seed, count, bad in pool.map(one, range(first, last + 1)):
        kills += count
        for item in bad:
            wrong += 1
            print("WRONG", *item[:4], "left", item[6], flush=True)
            for name, got, expected in zip(("code", "out", "err", "added"), item[4], item[5]):
                if got != expected:
                    print("  ", name, "got", str(got)[-600:], "expected", str(expected)[-600:], flush=True)
    print("programs", last - first + 1, "kills", kills, "wrong", wrong)
