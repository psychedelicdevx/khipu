import json, os, shutil, subprocess, sys, tempfile, time, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
PORT = os.environ.get("PORT", "18536")
binaries = [os.path.abspath(binary) for binary in sys.argv[1:]]
root = tempfile.mkdtemp()
folder, tapes = root + "/served", []


def ask(name):
    try:
        urllib.request.urlopen(f"http://127.0.0.1:{PORT}/{name}").read()
    except urllib.error.HTTPError as error:
        error.read()


for at, binary in enumerate(binaries):
    os.mkdir(folder)
    for name in "ab":
        open(f"{folder}/{name}", "w").write(f"first {name}")
    time.sleep(3.2)
    tapes.append(f"{root}/{at}.tape")
    env = {**os.environ, "FOLDER": folder, "PORT": PORT}
    server = subprocess.Popen([binary, "--record", tapes[at], HERE + "/taped.kp"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.4)
    for _ in range(60):
        ask("a"), ask("b")
    open(f"{folder}/a", "w").write("second a")
    os.remove(f"{folder}/b")
    for _ in range(20):
        ask("a"), ask("b")
    server.terminate()
    server.wait()
    shutil.rmtree(folder)

reads = []
for tape in tapes:
    lines = [json.loads(line) for line in open(tape)][1:]
    told = [(line["did"], json.dumps(line.get("with"))) for line in lines if line["did"] == "read_bytes#"]
    replays = [subprocess.run([binary, "replay", tape], capture_output=True, text=True) for binary in binaries]
    said = [(run.returncode, run.stdout, run.stderr) for run in replays]
    print(len(told), "files read on the tape,", len(set(told)), "different answers; replays", "the same" if all(one == said[0] for one in said) else "DIFFERENT", "with", said[0][1].count("first"), "first and", said[0][1].count("second"), "second answers, status", said[0][0])
    reads.append(sorted(told))
print("the reads on the tapes are", "the same" if all(one == reads[0] for one in reads) else "DIFFERENT")
shutil.rmtree(root)
