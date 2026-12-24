import http.client, os, shutil, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
PORT = int(os.environ.get("PORT", "18548"))


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as file:
        file.write(text)


def nothing(app):
    pass


def renamed(app):
    os.rename(app, app + ".old")


def replaced(app):
    write(app + ".new/data/name.txt", "new\n")
    os.rename(app, app + ".old")
    os.rename(app + ".new", app)


def replaced_by_hard_links(app):
    os.makedirs(app + ".new/data")
    os.link(app + "/data/name.txt", app + ".new/data/name.txt")
    os.rename(app, app + ".old")
    os.rename(app + ".new", app)


def folder_replaced(app):
    write(app + "/next/name.txt", "new\n")
    os.rename(app + "/data", app + "/before")
    os.rename(app + "/next", app + "/data")


def other_case(app):
    os.rename(app + "/data", app + "/between")
    os.rename(app + "/between", app + "/DATA")


def linked_outside(app):
    write(app + "/outside/name.txt", "outside\n")
    os.rename(app + "/data", app + "/before")
    os.symlink("outside", app + "/data")


def file_linked_outside(app):
    write(app + "/outside/name.txt", "outside\n")
    os.remove(app + "/data/name.txt")
    os.symlink("../outside/name.txt", app + "/data/name.txt")


def moved_out_and_linked(app):
    os.rename(app + "/data", app + "/elsewhere")
    os.symlink("elsewhere", app + "/data")


CHANGES = [nothing, renamed, replaced, replaced_by_hard_links, folder_replaced, other_case, linked_outside, file_linked_outside, moved_out_and_linked]


def ask(route):
    connection = http.client.HTTPConnection("127.0.0.1", PORT, timeout=10)
    connection.request("GET", route)
    reply = connection.getresponse()
    return reply.status, reply.read().decode().strip()


def run(binary, change, whole):
    root = os.path.realpath(tempfile.mkdtemp())
    app = root + "/app"
    write(app + "/data/name.txt", "first\n")
    time.sleep(3.2)
    env = {**os.environ, "FOLDER": app + "/data" if whole else "data", "PORT": str(PORT)}
    server = subprocess.Popen([binary, "--allow", "file=data,env,serve", HERE + "/moved.kp"], cwd=app, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(0.4)
        before = [ask("/served/name.txt") for _ in range(200)]
        assert set(before) == {(200, "first")}, set(before)
        change(app)
        return [sorted({ask(f"/{how}/name.txt") for _ in range(100)}) for how in ("served", "read")]
    finally:
        server.terminate()
        server.wait()
        shutil.rmtree(root)


for change in CHANGES:
    for whole in (False, True):
        answers = [run(os.path.abspath(binary), change, whole) for binary in sys.argv[1:]]
        same = all(answer == answers[0] for answer in answers)
        print(f"{change.__name__:24} {'whole' if whole else 'relative':9} {'the same' if same else 'DIFFERENT'}  {answers[0] if same else answers}", flush=True)
