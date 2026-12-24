import collections, hashlib, multiprocessing, os, random, re, shutil, stat, subprocess, sys, tempfile

NAMES = ["a", "b", "c", "A", "B", "x.txt", "X.TXT", "é", "é", "Ünï cödé", "日本", " ", "n,ame", "...", "..x", ".hidden", "file:", "-", "given", "later", "n" * 200]
STEPS = NAMES[:9] * 3 + NAMES[9:] + ["..", "..", "..", ".", "", "..namedfork/rsrc", "m" * 300]
EVERY = ["read", "read_bytes", "response", "exists", "list", "write", "write_bytes", "append", "delete", "sqlite_new", "sqlite_read", "certificate"]
ASKED = 24


def lines(what, path, at):
    path = '"' + path.replace("\\", "\\\\").replace('"', '\\"') + '"'
    return {
        "read": f"print(File.read({path}))",
        "read_bytes": f"print(File.read_bytes({path}).to_string())",
        "response": f"let r = Response.file({path})\nprint(r.status)\nprint(r.bytes)",
        "exists": f"print(File.exists({path}))",
        "list": f"print(File.list({path}))",
        "write": f'File.write({path}, "written {at}")',
        "write_bytes": f'File.write_bytes({path}, "bytes {at}".to_bytes())',
        "append": f'File.append({path}, "+{at}")',
        "delete": f"File.delete({path})",
        "sqlite_new": f'print(Sqlite.connect({path}).query("create table t{at} (n int)", []))',
        "sqlite_read": f'print(Sqlite.connect({path}).query("select name from sqlite_master", []))',
        "certificate": f"Http.serve_tls(18999, {path}, {path}, answer)",
    }[what]


def folders(top):
    found = [top]
    for base, names, _ in os.walk(top):
        found += [os.path.join(base, name) for name in names if not os.path.islink(os.path.join(base, name))]
    return sorted(found)


def entries(top):
    return sorted(os.path.join(base, name) for base, dirs, files in os.walk(top) for name in dirs + files)


def grow(dice, work):
    os.makedirs(work + "/given")
    os.makedirs(work + "/outside")
    os.makedirs(work + "/given2")
    count = 0
    for side in ("given", "outside", "given2"):
        for _ in range(dice.randint(1, 4)):
            path = os.path.join(dice.choice(folders(f"{work}/{side}")), dice.choice(NAMES))
            if not os.path.lexists(path):
                os.mkdir(path)
        for _ in range(dice.randint(3, 9)):
            path = os.path.join(dice.choice(folders(f"{work}/{side}")), dice.choice(NAMES))
            count += 1
            if not os.path.lexists(path):
                with open(path, "w") as file:
                    file.write(f"{side} {count}\n")
    if dice.random() < 0.5:
        shutil.copy(BASE, dice.choice(folders(f"{work}/{dice.choice(['given', 'outside'])}")) + "/b.db")
    for _ in range(dice.randint(1, 10)):
        side = dice.choice(["given", "given", "given", "outside", "."])
        place = dice.choice(folders(f"{work}/{side}")) if side != "." else work
        path = os.path.join(place, dice.choice(NAMES + ["link", "self", "loop"]))
        if os.path.lexists(path):
            continue
        way = dice.random()
        if way < 0.08:
            to = "."
        elif way < 0.16:
            to = dice.choice(["..", "../..", "../outside", "../given", "../../given/a", "../../outside/a"])
        elif way < 0.24:
            to = os.path.basename(path)
        elif way < 0.40:
            to = os.path.join(dice.choice([".", "..", "../outside", work + "/outside", work + "/given"]), dice.choice(["gone", "gone/deeper", "gone/"]))
        else:
            to = dice.choice(entries(work) or [work])
            if dice.random() < 0.5:
                to = os.path.relpath(to, place)
            if dice.random() < 0.15:
                to += "/"
        os.symlink(to, path)
    for _ in range(dice.choice([0, 0, 1, 2])):
        whole = [path for path in entries(work) if os.path.isfile(path) and not os.path.islink(path)]
        path = os.path.join(dice.choice(folders(work)), dice.choice(NAMES + ["hard"]))
        if whole and not os.path.lexists(path):
            os.link(dice.choice(whole), path)
    if dice.random() < 0.15:
        path = dice.choice(entries(work))
        if not os.path.islink(path) and path not in (work + "/given", work + "/outside"):
            os.chmod(path, dice.choice([0, 0o111, 0o444, 0o555]))


def other_case(dice, path):
    head, _, tail = path.rpartition("given")
    return head + dice.choice(["GIVEN", "Given"]) + tail if head or path.startswith("given") else path


def plan(seed, work):
    dice = random.Random(seed)
    grow(dice, work)
    cwd = dice.choice([work, work, work, work + "/given", work + "/outside"])
    shorter = work.removeprefix("/private")
    behind = "/System/Volumes/Data" + work
    here = os.path.relpath(work, cwd)
    bases = [here] * 5 + [work] * 5 + [shorter, behind]
    known = [os.path.relpath(path, work) for path in entries(work)]
    near = [path for path in known if path.startswith("given/") and not os.path.isdir(f"{work}/{path}")]

    def named(kind):
        if kind == "list":
            tail = dice.choice(["given"] * 16 + ["given/", "given/../given", "given/.", "given/a", "given/later", "given/later/still", "given/x.txt", "link", "outside/../given", "missing"])
        else:
            tail = dice.choice(["given"] * 6 + ["outside", "given2", "link", "."])
            if dice.random() < 0.75:
                tail = dice.choice(near if near and dice.random() < 0.7 else known)
                if dice.random() < 0.2:
                    tail += "/" + dice.choice(STEPS)
            else:
                for _ in range(dice.randint(0, 4)):
                    tail += "/" + dice.choice(STEPS)
            if dice.random() < 0.12:
                tail += dice.choice(["/", "//", "/.", "/.."])
            if dice.random() < 0.06:
                first, _, rest = tail.partition("/")
                tail = first + "/" + dice.choice(["self/", "./", "a/../", "/"]) * dice.choice([20, 40, 150]) + rest
            if dice.random() < 0.05:
                tail = tail.swapcase()
        base = dice.choice(bases)
        path = tail if base == "." else f"{base}/{tail}"
        return other_case(dice, path) if dice.random() < 0.08 else path

    listed = [f"file={named('list')}" for _ in range(dice.choice([1, 1, 1, 2]))]
    listed = [item for item in listed if "," not in item and "\n" not in item] or ["file=given"]
    asked = []
    for _ in range(ASKED):
        path = named("path")
        if dice.random() < 0.02:
            path = f"/.vol/{dice.choice(['given', 'outside'])}/{dice.choice(NAMES)}"
        asked.append((dice.choice(EVERY), path))
    return cwd, ",".join(listed + ["serve"]), asked


def snapshot(work):
    seen = {}
    for path in [work, *entries(work)]:
        about = os.lstat(path)
        if stat.S_ISREG(about.st_mode):
            os.chmod(path, 0o600)
            with open(path, "rb") as file:
                what = hashlib.sha1(file.read()).hexdigest()
        else:
            what = os.readlink(path) if stat.S_ISLNK(about.st_mode) else "folder"
        seen[os.path.relpath(path, work)] = what
    return seen


def open_up(work):
    for path, _, _ in os.walk(work):
        os.chmod(path, 0o700)
        for name in os.listdir(path):
            inside = os.path.join(path, name)
            if not os.path.islink(inside) and os.path.isdir(inside):
                os.chmod(inside, 0o700)


def clear(work):
    if os.path.lexists(work):
        open_up(work)
        shutil.rmtree(work)


def run(binary, seed, work, program):
    clear(work)
    os.makedirs(work)
    cwd, listed, asked = plan(seed, work)
    numbers = {side: "{0.st_dev}/{0.st_ino}/".format(os.stat(f"{work}/{side}")) for side in ("given", "outside")}
    with open(program, "w") as file:
        file.write('fn answer(r: Request) -> Response { return Response.text("x") }\n')
        for at, (what, path) in enumerate(asked):
            for side, number in numbers.items():
                path = path.replace(f"/.vol/{side}/", "/.vol/" + number)
            file.write(f'test "{at}" {{\nprint("=== {at}")\n{lines(what, path, at)}\n}}\n')
    done = subprocess.run([binary, "test", "--allow", listed, program], cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
    said = done.stdout.decode(errors="replace")
    for side, number in numbers.items():
        said = said.replace(number, side + "/")
    if said.startswith("error: --allow"):
        open_up(work)
        return listed, asked, [("no list", said)] * len(asked), snapshot(work)
    answers = []
    for at in range(len(asked)):
        part = said.partition(f"=== {at}\n")[2].partition("\n=== ")[0]
        failed = re.search(r"error\[(K\d+)\]: (.*)", part)
        answers.append((failed[1], failed[2]) if failed else ("given", part.partition(f"  ✓ {at}")[0]))
    if any(f"=== {at}\n" not in said for at in range(len(asked))):
        raise SystemExit(f"seed {seed}: not every question was asked\n{said[-2000:]}")
    open_up(work)
    return listed, asked, answers, snapshot(work)


def shorter(text):
    return re.sub(r"(.{1,7}?)\1{9,}", lambda found: f"<{found[1]} many times>", text.replace(TOP, "TOP"))


def one(job):
    seed, old, new = job
    top = f"{TOP}/{multiprocessing.current_process().name}"
    os.makedirs(top, exist_ok=True)
    first = run(old, seed, top + "/work", top + "/p.kp")
    second = run(new, seed, top + "/work", top + "/p.kp")
    assert first[:2] == second[:2]
    listed, asked = first[:2]
    counts, different = collections.Counter(), []
    for (what, path), was, now in zip(asked, first[2], second[2]):
        counts[what, "refused" if was[0] == "K804" else "given" if was[0] == "given" else was[0] if was[0] == "no list" else "failed"] += 1
        if was != now:
            kind = "REFUSED BEFORE, NOT NOW" if was[0] == "K804" else "refused now" if now[0] == "K804" else "another answer"
            different.append((kind, seed, listed, what, path, was, now))
    if first[3] != second[3]:
        changed = {name for name in first[3].keys() | second[3].keys() if first[3].get(name) != second[3].get(name)}
        kind = "another tree" if different else "ANOTHER TREE, SAME ANSWERS"
        different.append((kind, seed, listed, "", sorted(changed), "", ""))
    clear(top + "/work")
    return counts, different


if __name__ == "__main__":
    old, new, count = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), int(sys.argv[3])
    start = int(sys.argv[4]) if len(sys.argv) > 4 else 0
TOP = os.path.join(os.path.realpath(tempfile.gettempdir()), "khipu-trees")
BASE = TOP + "/base.db"

if __name__ == "__main__":
    import sqlite3
    os.makedirs(TOP, exist_ok=True)
    if not os.path.exists(BASE):
        base = sqlite3.connect(BASE)
        base.execute("create table kept (n int)")
        base.commit()
        base.close()
    counts, different = collections.Counter(), []
    with multiprocessing.get_context("fork").Pool(4) as pool:
        for some, others in pool.imap_unordered(one, [(seed, old, new) for seed in range(start, start + count)], 8):
            counts += some
            different += others
    print(f"{count} trees, {sum(counts.values())} questions")
    for what in EVERY:
        print(f"  {what:12}" + "".join(f" {counts[what, answer]:6} {answer}" for answer in ("given", "refused", "failed", "no list")))
    print("different:", dict(collections.Counter(kind for kind, *_ in different)) or "none")
    different.sort(key=lambda found: (found[0].islower(), found[0] == "refused now", found[1]))
    for kind, seed, listed, what, path, was, now in different[: int(os.environ.get("SHOW", 30))]:
        print(shorter(f"{kind}: seed {seed}, {listed}\n    {what} {path!r}\n    was {was}\n    now {now}"))
    shutil.rmtree(TOP)
