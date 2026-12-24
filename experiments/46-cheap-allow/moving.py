import collections, ctypes, fcntl, http.client, json, mmap, multiprocessing, os, random, select, shutil, struct, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
FOLD = ["caf\u00e9", "cafe\u0301"]
READS = ["served"] * 6 + ["read"] * 3 + ["bytes"]
WRITES = ["append", "append", "write"]
OTHERS = ["exists", "list", "delete", "append", "write"]
BATCH = 40
SWAP = 2
MOST_CALLS = 60
MAIN_TOO = "given by main too, at one of its calls"
LIBC = ctypes.CDLL(None)


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as file:
        file.write(text)


def remove(path):
    if os.path.isdir(path) and not os.path.islink(path):
        shutil.rmtree(path)
    else:
        os.unlink(path)


def files(top):
    return sorted(os.path.join(base, name) for base, _, names in os.walk(top) for name in names)


def folders(top):
    found = [os.path.join(base, name) for base, names, _ in os.walk(top) for name in names]
    return sorted(path for path in found if not os.path.islink(path))


def grow(dice, work):
    given = dice.choice(["data", "data", "data", *FOLD])
    app = "up/over/app"
    data = dice.choice([f"{app}/{given}"] * 4 + [f"up/store/{given}", app])
    count = 0
    for top in (data, "up/over/spare/" + given, "outside", "outside/" + given):
        for name in ["name.txt", "other.txt", "sub/name.txt", "sub/deep/name.txt", dice.choice(FOLD) + ".txt", "sub/" + dice.choice(["Name.TXT", "x"])]:
            if name == "name.txt" or dice.random() < 0.8:
                count += 1
                put(f"{work}/{top}/{name}", f"{count} {'given' if top == data else top.split('/')[-1]}\n")
    os.makedirs(f"{work}/{app}", exist_ok=True)
    for _ in range(dice.randint(0, 3)):
        link(dice, work, data)
    for _ in range(dice.choice([0, 0, 1])):
        hard(dice, work)
    cwd = dice.choice([app] * 6 + [data, "up", f"{data}/sub"])
    cwd = cwd if os.path.isdir(f"{work}/{cwd}") else app
    listed = dice.choice([os.path.relpath(f"{work}/{data}", f"{work}/{cwd}")] * 2 + [f"{work}/{data}"])
    return cwd, data, listed


def link(dice, work, data):
    place = dice.choice([data, data, data + "/sub", "up/over/app", "up"])
    path = f"{work}/{place}/{dice.choice(['in', 'to', 'last.txt'])}"
    if os.path.isdir(os.path.dirname(path)) and not os.path.lexists(path):
        to = dice.choice(folders(work) + files(work) + [work + "/nothing"])
        os.symlink(to if dice.random() < 0.5 else os.path.relpath(to, os.path.dirname(path)), path)


def hard(dice, work):
    one = dice.choice([path for path in files(work) if not os.path.islink(path)])
    path = f"{dice.choice(folders(work))}/{dice.choice(['hard.txt', 'other.txt'])}"
    if not os.path.lexists(path):
        os.link(one, path)


def wanted(dice, work, cwd, data):
    here = f"{work}/{cwd}"
    inside = files(f"{work}/{data}")
    found = []
    for _ in range(6):
        path = dice.choice(inside * 3 + files(work) + [f"{work}/{data}/new.txt", f"{work}/{data}/sub/new.txt", f"{work}/{data}"])
        near = os.path.relpath(path, here)
        way = dice.random()
        if way < 0.55:
            path = near
        elif way < 0.80:
            pass
        elif way < 0.85:
            path = "./" + near
        elif way < 0.90:
            path = f"{os.path.dirname(path)}/../{os.path.basename(os.path.dirname(path))}/{os.path.basename(path)}"
        elif way < 0.95:
            path = near.swapcase() if dice.random() < 0.5 else near.replace(FOLD[0], FOLD[1])
        else:
            path = near.replace(FOLD[1], FOLD[0]) + dice.choice(["", "/", "/."])
        found.append(path)
    return found


class Work:
    def __init__(self, work, dice, cwd, data):
        self.work, self.dice, self.cwd, self.data = work, dice, cwd, data
        self.count = 0

    def at(self, path):
        return f"{self.work}/{path}"

    def fresh(self, name):
        self.count += 1
        return f"{name}{self.count}"

    def target(self):
        dice = self.dice
        above = [self.cwd]
        while "/" in above[-1]:
            above.append(above[-1].rpartition("/")[0])
        inner = [os.path.relpath(path, self.work) for path in folders(self.at(self.data))]
        ones = [os.path.relpath(path, self.work) for path in files(self.at(self.data))]
        kind = dice.random()
        group = [self.cwd] if kind < 0.30 else above if kind < 0.45 else [self.data] if kind < 0.62 else inner if kind < 0.75 else ones
        group = [path for path in group if os.path.lexists(self.at(path))]
        return dice.choice(group) if group else None

    def plan(self):
        dice, path = self.dice, self.target()
        away = [name for name in self.moved if os.path.lexists(self.at(name[0]))] if hasattr(self, "moved") else []
        if away and dice.random() < 0.25:
            old, new = dice.choice(away)
            return [("remove", new)] * os.path.lexists(self.at(new)) + [("rename", old, new)]
        if path is None:
            return []
        folder = os.path.isdir(self.at(path)) and not os.path.islink(self.at(path))
        old, new = self.fresh(path + ".old"), self.fresh(path + ".new")
        self.moved = [*getattr(self, "moved", []), (old, path)]
        aside = [("rename", path, old)]
        outside = dice.choice(["outside", "up/over/spare"]) if folder else "outside/name.txt"
        choices = [
            aside,
            [("rename", path, "outside/" + os.path.basename(new))],
            [("fresh", path, new), *aside, ("rename", new, path)],
            [("same", path, new), *aside, ("rename", new, path)],
            [*aside, ("symlink", self.at(old), path)],
            [*aside, ("symlink", os.path.basename(old), path)],
            [*aside, ("symlink", self.at(outside), path)],
            [("rename", path, old), ("rename", outside, path)],
            [("swap", path, outside)],
            [("fresh", path, new), ("swap", path, new)],
            [("remove", path)],
            [("fresh", path, new), ("remove", path), ("rename", new, path)],
            [("rename", path, new), ("rename", new, os.path.dirname(path) + "/" + self.other(os.path.basename(path)))],
        ]
        if not folder:
            choices += [
                [("remove", path), ("hard", "outside/name.txt", path)],
                [("hard", path, "outside/" + self.fresh("more"))],
                [("hard", path, "outside/" + self.fresh("more")), ("remove", path)],
                [("text", path, "again\n")],
            ]
        return dice.choice(choices)

    def other(self, name):
        for one, two in (FOLD, FOLD[::-1]):
            if one in name:
                return name.replace(one, two)
        return name.swapcase()


def apply(work, step):
    what, *rest = step
    at = lambda path: f"{work}/{path}"
    if what == "rename":
        os.rename(at(rest[0]), at(rest[1]))
    elif what == "swap":
        if LIBC.renamex_np(at(rest[0]).encode(), at(rest[1]).encode(), SWAP):
            raise OSError("no swap")
    elif what == "remove":
        remove(at(rest[0]))
    elif what == "symlink":
        os.symlink(rest[0].replace("WORK", work), at(rest[1]))
    elif what == "hard":
        os.link(at(rest[0]), at(rest[1]))
    elif what == "text":
        with open(at(rest[0]), "w") as file:
            file.write(rest[1])
    elif os.path.isdir(at(rest[0])) and not os.path.islink(at(rest[0])):
        copy = os.link if what == "same" else lambda a, b: renew(a, b)
        shutil.copytree(at(rest[0]), at(rest[1]), symlinks=True, copy_function=copy)
    elif what == "same":
        os.link(at(rest[0]), at(rest[1]))
    else:
        renew(at(rest[0]), at(rest[1]))


def renew(old, new):
    with open(old) as file:
        text = file.read()
    put(new, "renewed " + text)


def change(work, steps):
    done = []
    for step in steps:
        try:
            apply(work, step)
            done.append(step)
        except OSError:
            done.append(("failed", *step))
    return done


def snapshot(work):
    seen = {}
    for base, names, ones in os.walk(work):
        for name in names + ones:
            path = os.path.join(base, name)
            if os.path.islink(path):
                seen[os.path.relpath(path, work)] = "to " + os.readlink(path).replace(work, "WORK")
            elif os.path.isfile(path):
                with open(path) as file:
                    seen[os.path.relpath(path, work)] = file.read()
            else:
                seen[os.path.relpath(path, work)] = None
    return seen


def held(work, root):
    inside, everything = set(), {}
    for path in files(work):
        if not os.path.islink(path):
            about = os.stat(path)
            with open(path) as file:
                everything[about.st_ino] = file.read()
            if (path + "/").startswith(root + "/"):
                inside.add(about.st_ino)
    return inside, everything


class Server:
    def __init__(self, binary, work, cwd, listed, paths, port, first):
        self.work, self.port = work, port
        self.gate_path = work + ".gate"
        with open(self.gate_path, "wb") as file:
            file.write(bytes(4096))
        self.file = open(self.gate_path, "r+b")
        self.gate = mmap.mmap(self.file.fileno(), 4096)
        env = {**os.environ, "PATHS": "\n".join(paths), "PORT": str(port), "GATE": self.gate_path, "DYLD_INSERT_LIBRARIES": GATE}
        stand = os.open(f"{work}/{cwd}", os.O_RDONLY)
        first()
        real = fcntl.fcntl(stand, fcntl.F_GETPATH, bytes(1024)).split(b"\0")[0].decode()
        self.root = os.path.realpath(os.path.join(real, listed))
        self.log = open(work + ".log", "w+")
        self.process = subprocess.Popen([binary, "--allow", f"file={listed},env,serve", HERE + "/moving.kp"], preexec_fn=lambda: os.fchdir(stand), env=env, stdout=subprocess.PIPE, stderr=self.log)
        os.close(stand)
        self.started = b"listening" in self.process.stdout.readline()
        self.connection = http.client.HTTPConnection("127.0.0.1", port, timeout=20)
        if self.started:
            self.connection.connect()

    def word(self, at, value=None):
        if value is None:
            return struct.unpack_from("i", self.gate, at * 4)[0]
        struct.pack_into("i", self.gate, at * 4, value)

    def ask(self, how, at, stop_at=0, then=None):
        if not self.started:
            return ("not started", ""), False
        self.word(0, 0)
        self.word(2, 0)
        self.word(1, stop_at)
        self.connection.request("GET", f"/{how}/{at}")
        reached = False
        if stop_at:
            waiting = self.connection.sock
            while not select.select([waiting], [], [], 0.0002)[0]:
                if self.word(2) == 1:
                    reached = True
                    then()
                    self.word(2, 2)
                    break
        reply = self.connection.getresponse()
        body = reply.read().decode(errors="replace").replace(self.work, "WORK")
        self.word(1, 0)
        self.calls = self.word(0)
        if reply.status == 200:
            return ("given", body), reached
        return self.reason(reply.getheader("x-request-id"), reply.status, body), reached

    def reason(self, number, status, body):
        until = time.time() + 2
        while time.time() < until:
            with open(self.work + ".log") as log:
                for line in log:
                    if number and number in line and line.endswith("\n"):
                        said = json.loads(line)
                        return said["code"], said["message"].replace(self.work, "WORK")
            time.sleep(0.001)
        return str(status), body

    def stop(self):
        self.connection.close()
        self.process.kill()
        self.process.wait()
        self.process.stdout.close()
        self.log.close()
        self.gate.close()
        self.file.close()
        os.unlink(self.gate_path)
        os.unlink(self.work + ".log")


def play(binary, seed, work, port, script, forced=0):
    dice = random.Random(seed)
    cwd, data, listed = grow_again(dice, seed, work)
    paths = wanted(dice, work, cwd, data)
    listed = listed.replace("WORK", work)
    plans = Work(work, random.Random(seed + 1), cwd, data)
    said, record = [], []

    def turn():
        steps = script.pop(0) if script is not None else plans.plan()
        steps = [tuple(part.replace(work, "WORK") for part in step) for step in steps]
        record.append(steps)
        said.append(("change", change(work, steps)))

    server = Server(binary, work, cwd, listed, paths, port, turn if dice.random() < 0.25 else lambda: None)
    try:
        for _ in range(dice.choice([0, 1, 1, 2, 3])):
            for _ in range(dice.randint(2, 4)):
                at = dice.randrange(len(paths))
                how = dice.choice(READS) if dice.random() < 0.8 else dice.choice(OTHERS)
                for _ in range(1 if how in OTHERS else 2):
                    said.append((how, paths[at].replace(work, "WORK"), server.ask(how, at)[0]))
            turn()
            at = dice.randrange(len(paths))
            for how in dice.sample(["served", "read", "bytes"], 2):
                said.append((how, paths[at].replace(work, "WORK"), server.ask(how, at)[0]))
        tree = snapshot(work)
        said.append(("started", server.started))
        at, how = dice.randrange(len(paths)), dice.choice(READS + WRITES)
        asked = how, paths[at].replace(work, "WORK")
        steps = script.pop(0) if script is not None else plans.plan()
        steps = [tuple(part.replace(work, "WORK") for part in step) for step in steps]
        record.append(steps)
        writes = how in WRITES
        if not writes:
            server.ask(how, at)
        if script is None:
            before = server.ask(how, at)[0]
            real = change(work, steps)
            after = server.ask(how, at)[0]
            return cwd, data, listed.replace(work, "WORK"), said, tree, record, (asked, steps, before, after)
        if not writes:
            server.ask(how, at)
        calls = server.calls if server.started and not writes else 12
        stop_at = forced or dice.randint(1, max(calls, 1))
        start, middle, end = held(work, server.root), [], []

        def now():
            middle.append(held(work, server.root))
            change(work, steps)
            end.append(held(work, server.root))

        answer, reached = server.ask(how, at, stop_at, now)
        if not reached:
            change(work, steps)
        return cwd, data, listed.replace(work, "WORK"), said, tree, record, (answer, reached, stop_at, start, middle, end, held(work, server.root))
    finally:
        server.stop()


def grow_again(dice, seed, work):
    cwd, data, listed = grow(dice, work + ".model")
    shutil.rmtree(work + ".model")
    return cwd, data, listed.replace(work + ".model", "WORK")


def judge(before, after, during):
    answer, reached, _, start, middle, end, last = during
    if not reached:
        return "not reached"
    (inside, was), (left, now) = middle[0], end[0]
    for number, text in was.items():
        if number not in start[0] and number not in inside and start[1].get(number) != text:
            return "WRITTEN OUTSIDE"
    for number, text in last[1].items():
        if number not in inside | left | last[0] and now.get(number) != text:
            return "WRITTEN OUTSIDE"
    if answer[0] != "given":
        return "as before or after" if answer in (before, after) else "refused" if answer[0] == "K804" else "another error"
    if before[0] == after[0] == "K804":
        return "REFUSED BEFORE AND AFTER, GIVEN"
    if answer in (before, after):
        return "as before or after"
    texts = {everything[number] for kept, everything in (middle[0], end[0]) for number in kept}
    if answer[1] not in texts and answer[1] not in ("done", ""):
        return "FROM OUTSIDE"
    return "a mixed answer"


def main_at_every_call(old, seed, top, port, script):
    works = [f"{top}/{seed}-{at:02}" for at in range(1, MOST_CALLS + 1)]
    for work in works:
        grow(random.Random(seed), work)
    time.sleep(3.2)
    answers = []
    for at, work in enumerate(works, 1):
        answer, reached, *_ = play(old, seed, work, port, list(script), at)[6]
        shutil.rmtree(work)
        if reached:
            answers.append(answer)
    return answers


def one(batch):
    seeds, old, new = batch
    top = f"{TOP}/{os.getpid()}"
    port = 21000 + (os.getpid() % 2000) * 4
    os.makedirs(top, exist_ok=True)
    for seed in seeds:
        for side in "abc":
            grow(random.Random(seed), f"{top}/{seed}{side}")
    time.sleep(3.2)
    counts, different = collections.Counter(), []
    for seed in seeds:
        works = [f"{top}/{seed}{side}" for side in "abc"]
        first = play(old, seed, works[0], port, None)
        second = play(new, seed, works[1], port + 1, list(first[5]))
        third = play(old, seed, works[2], port + 2, list(first[5]))
        cwd, data, listed, said, tree, _, (asked, steps, before, after) = first
        about = f"seed {seed}, runs in {cwd}, given {data} as {listed}"
        for was, now in zip(said, second[3]):
            if was[0] in ("change", "started"):
                counts[f"{was[0]} {was[1]}" if was[0] == "started" else "change"] += 1
            else:
                counts["between", "refused" if was[2][0] == "K804" else "given" if was[2][0] == "given" else "failed"] += 1
            if was != now:
                kind = "another start" if was[0] in ("change", "started") else "REFUSED BEFORE, NOT NOW" if was[-1][0] == "K804" else "refused now" if now[-1][0] == "K804" else "another answer"
                different.append((kind, about, said[: said.index(was)][-6:], was, now))
        if tree != second[4]:
            different.append(("ANOTHER TREE", about, [], {k: v for k, v in tree.items() if second[4].get(k, 0) != v}, {k: v for k, v in second[4].items() if tree.get(k, 0) != v}))
        if said != third[3] or tree != third[4]:
            different.append(("MAIN DIFFERS FROM ITSELF", about, [], "", ""))
        for name, run in (("new", second), ("main", third)):
            verdict = judge(before, after, run[6])
            if name == "new" and verdict == "REFUSED BEFORE AND AFTER, GIVEN" and run[6][0] in main_at_every_call(old, seed, top, port + 3, first[5]):
                verdict = MAIN_TOO
            counts["during", name, verdict] += 1
            if verdict.isupper() or name == "new" and verdict in ("a mixed answer", "another error", MAIN_TOO):
                different.append((f"during, {name}: {verdict}", about, [asked, steps, f"call {run[6][2]}"], (before, after), run[6][0]))
    for seed in seeds:
        for side in "abc":
            shutil.rmtree(f"{top}/{seed}{side}")
    return counts, different


if __name__ == "__main__":
    old, new, count = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), int(sys.argv[3])
    start = int(sys.argv[4]) if len(sys.argv) > 4 else 0
    GATE = os.path.abspath(os.environ["GATE"])
    TOP = os.path.join(os.path.realpath(tempfile.gettempdir()), "khipu-moving")
    seeds = list(range(start, start + count))
    batches = [(seeds[at : at + BATCH], old, new) for at in range(0, count, BATCH)]
    counts, different = collections.Counter(), []
    with multiprocessing.get_context("fork").Pool(int(os.environ.get("WORKERS", 6))) as pool:
        for some, others in pool.imap_unordered(one, batches):
            counts += some
            different += others
    print(f"{count} trees")
    for key, number in sorted(counts.items(), key=str):
        print(f"  {' '.join(key) if isinstance(key, tuple) else key:50} {number}")
    print("different:", dict(collections.Counter(kind for kind, *_ in different)) or "none")
    different.sort(key=lambda found: (found[0].startswith("during") and not found[0].partition(": ")[2].isupper(), found[0], len(str(found[2]))))
    shown = collections.Counter()
    for kind, about, led, was, now in different:
        shown[kind] += 1
        if shown[kind] <= int(os.environ.get("SHOW", 4)):
            print(f"\n{kind}: {about}")
            for line in led:
                print("   ", line)
            print("    was", was, "\n    now", now)
    shutil.rmtree(TOP)
