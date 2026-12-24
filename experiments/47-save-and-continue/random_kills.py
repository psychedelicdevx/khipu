import os, random, signal, subprocess, sys, tempfile, time

tried, program, passes, every = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
expected = open(sys.argv[5], "rb").read()
limit = time.time() + float(sys.argv[6])
r = random.Random(int(sys.argv[7]) if len(sys.argv) > 7 else None)
kills = saving = wrong = whole = 0
for _ in range(passes):
    with tempfile.TemporaryDirectory() as folder:
        while time.time() < limit:
            with open(os.path.join(folder, "out"), "wb") as out:
                child = subprocess.Popen([tried, "--keep", os.path.join(folder, "state"), os.path.basename(program)],
                                         cwd=os.path.dirname(program) or ".", stdout=out, stderr=subprocess.PIPE,
                                         env={**os.environ, "KHIPU_KEEP_EVERY": every})
                try:
                    _, said = child.communicate(timeout=r.uniform(0.02, 2.0))
                except subprocess.TimeoutExpired:
                    child.kill()
                    child.communicate()
                    kills += 1
                    saving += os.path.exists(os.path.join(folder, "state.khipu-new"))
                    printed = open(os.path.join(folder, "out"), "rb").read()
                    if not expected.startswith(printed):
                        wrong += 1
                        print("WRONG lines", printed[-200:], flush=True)
                    continue
            printed = open(os.path.join(folder, "out"), "rb").read()
            whole += 1
            if child.returncode != 0 or printed != expected or [line for line in said.splitlines() if b'after its end' not in line]:
                wrong += 1
                print("WRONG end", child.returncode, said[-300:], printed[-200:], flush=True)
            break
print(os.path.basename(program), "kills", kills, "during a save", saving, "whole runs", whole, "wrong", wrong, flush=True)
