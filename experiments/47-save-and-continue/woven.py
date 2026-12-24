import os, random, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

given = {}
source = (Path(__file__).parent.parent / "31-weave-copies" / "generated.py").read_text()
exec(source.split("\nbefore, after")[0], given)
alike = lambda text: "".join(line for line in text.splitlines(True) if not line.startswith(("warning:", "kept ")) and "after its end" not in line)
ran = given["outcome"]


def outcome(*args):
    got = ran(*args)
    return got if got == "did not end" else (got[0], got[1], alike(got[2]))


given["outcome"] = outcome
plain, tried = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])


def one(seed):
    r = random.Random(seed)
    text = given["program"](r)
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "main.kp"
        wanted = given["seen"](plain, path, given["alone"](text), False, 3)
        path.write_text(text)
        kills = saves = 0
        while True:
            limit = r.uniform(0.01, 0.06) if kills < 60 else 60
            child = subprocess.Popen([tried, "--keep", "state", "main.kp"], cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                     text=True, env={**os.environ, "KHIPU_KEEP_EVERY": "0", "KHIPU_KEEP_REPORT": "1"})
            try:
                out, said = child.communicate(timeout=limit)
            except subprocess.TimeoutExpired:
                child.kill()
                saves += child.communicate()[1].count("kept ")
                if limit == 60:
                    return seed, kills, saves, "did not end"
                kills += 1
                continue
            saves += said.count("kept ")
            said = re.sub(r"\S*\.kp", "", alike(said))
            got = given["reports"]((child.returncode, out if child.returncode == 0 else "", said))
            return seed, kills, saves, None if got <= wanted else (got, wanted)


first, last = int(sys.argv[3]), int(sys.argv[4])
kills = saves = wrong = 0
with ThreadPoolExecutor(3) as pool:
    for seed, killed, saved, bad in pool.map(one, range(first, last + 1)):
        kills, saves = kills + killed, saves + saved
        if bad:
            wrong += 1
            print("WRONG", seed, "kills", killed, str(bad)[:1500], flush=True)
print("programs", last - first + 1, "kills", kills, "saves", saves, "wrong", wrong)
