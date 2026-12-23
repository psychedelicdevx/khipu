import collections, http.client, json, mmap, os, re, shutil, subprocess, sys, tempfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
PORT = int(os.environ.get("PORT", "18534"))
CONNECTIONS = 64


def write(path, text, how="w"):
    with open(path, how) as file:
        file.write(text)


def same_length(path, outside):
    with open(path, "r+") as file:
        file.write("CHANGED")


def restored(path, outside):
    before = os.stat(path)
    same_length(path, outside)
    os.utime(path, ns=(before.st_atime_ns, before.st_mtime_ns))


def renamed_copy(path, outside):
    shutil.copy2(path, path + ".new")
    restored(path + ".new", outside)
    os.rename(path + ".new", path)


def directory(path, outside):
    os.remove(path)
    os.mkdir(path)


def link_moved(path, outside, to=None):
    to = to or path + ".other"
    write(to, "CHANGED text")
    os.symlink(to, path + ".link")
    os.rename(path + ".link", path)


def mapped(path, outside):
    with open(path, "r+b") as file:
        memory = mmap.mmap(file.fileno(), 0)
        memory[:7] = b"CHANGED"
        OPEN.append(memory)


OPEN = []
CHANGES = {
    "nothing": lambda path, outside: None,
    "written, same length": same_length,
    "written, times set back": restored,
    "appended": lambda path, outside: write(path, "more", "a"),
    "truncated": lambda path, outside: os.truncate(path, 4),
    "emptied": lambda path, outside: os.truncate(path, 0),
    "grown to 100 KB": lambda path, outside: write(path, "x" * 100_000),
    "replaced by a rename": renamed_copy,
    "deleted": lambda path, outside: os.remove(path),
    "not readable": lambda path, outside: os.chmod(path, 0),
    "a folder in its place": directory,
    "a link that moved": link_moved,
    "a link that moved outside": lambda path, outside: link_moved(path, outside, outside),
    "written through a mapping": mapped,
}


def ask(name, times):
    answers = collections.Counter()
    ready, lock = threading.Barrier(CONNECTIONS), threading.Lock()

    def one():
        connection = http.client.HTTPConnection("127.0.0.1", PORT, timeout=10)
        connection.connect()
        ready.wait()
        for _ in range(times):
            connection.request("GET", "/" + name)
            reply = connection.getresponse()
            body = reply.read()
            headers = sorted((k, v) for k, v in reply.getheaders() if k != "x-request-id")
            with lock:
                answers[reply.status, str(headers), body] += 1
        connection.close()

    threads = [threading.Thread(target=one) for _ in range(CONNECTIONS)]
    [thread.start() for thread in threads]
    [thread.join() for thread in threads]
    return answers


def run(binary):
    root = os.path.realpath(tempfile.mkdtemp())
    folder, outside = root + "/served", root + "/outside"
    os.mkdir(folder)
    names = {what: f"f{at}" for at, what in enumerate(CHANGES)}
    for name in names.values():
        write(f"{folder}/{name}", "first text\n")
    log = open(root + "/log", "w+")
    allow = f"file={folder},env,serve={PORT}"
    env = {**os.environ, "FOLDER": folder, "PORT": str(PORT)}
    server = subprocess.Popen([binary, "--allow", allow, HERE + "/files.kp"], env=env, stdout=log, stderr=log)
    results = {}
    try:
        time.sleep(3.5)
        for what, change in CHANGES.items():
            path = f"{folder}/{names[what]}"
            assert [key[2] for key in ask(names[what], 5)] == [b"first text\n"]
            change(path, outside)
            answers = ask(names[what], 5)
            later = None
            if len(answers) > 1 or [key[2] for key in answers] == [b"first text\n"]:
                time.sleep(1.1)
                later = ask(names[what], 5)
            results[what] = answers, later
    finally:
        server.terminate()
        server.wait()
    log.seek(0)
    errors = collections.Counter()
    for line in log:
        if line.startswith("{"):
            said = json.loads(line)
            line = f"{said['level']} {said.get('code')} {said['message']}"
        errors[line.replace(root, "").strip()] += 1
    shutil.rmtree(root)
    return {what: [part and {(s, h.replace(root, ""), b): n for (s, h, b), n in part.items()} for part in pair] for what, pair in results.items()}, errors


def short(answers):
    return ", ".join(f"{n} x {status} {body[:14]!r} ({len(body)})" for (status, _, body), n in sorted(answers.items()))


runs = [run(os.path.abspath(binary)) for binary in sys.argv[1:]]
for what in CHANGES:
    same = all(found[what] == runs[0][0][what] for found, _ in runs)
    print(f"{what:27} {'the same' if same else 'DIFFERENT'}")
    for binary, (found, _) in zip(sys.argv[1:], runs):
        now, later = found[what]
        print(f"    {os.path.basename(binary):12} {short(now)}" + (f"; after 1.1 s {short(later)}" if later else ""))
print("error lines", "the same" if all(errors == runs[0][1] for _, errors in runs) else [errors for _, errors in runs])
for line, n in sorted(runs[0][1].items()):
    print(f"    {n:4} {line.rstrip()[:150]}")
