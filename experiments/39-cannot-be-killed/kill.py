import os
import random
import re
import signal
import subprocess
import sys
import tempfile
import time


COUNT = 1 if os.environ.get("KHIPU_KEEP") else 3


def start(khipu, program, place, node, first):
    words = [khipu, "cluster", program, place, str(node), str(COUNT)]
    words += ["first"] if first or COUNT == 1 else []
    log = open(os.path.join(place, f"log{node}"), "ab")
    return subprocess.Popen(words, stdin=subprocess.DEVNULL, stdout=log, stderr=log)


def member(place, node, process):
    try:
        with open(os.path.join(place, f"{node}.in")) as file:
            return file.read() == str(process.pid)
    except FileNotFoundError:
        return False


def held(nodes):
    pids = ",".join(str(node.pid) for node in nodes)
    listed = subprocess.run(["ps", "-o", "rss=", "-p", pids], capture_output=True, text=True)
    return sum(int(size) for size in listed.stdout.split()) / 1024


def run(khipu, program, gap, rng, limit):
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as place:
        begun = time.monotonic()
        nodes = []
        kills, late = [], 0
        peak, look = 0, 0
        status = os.path.join(place, "status")
        try:
            for node in range(COUNT):
                nodes.append(start(khipu, program, place, node, node == 0))
                while not member(place, node, nodes[node]) and not os.path.exists(status):
                    if nodes[node].poll() is not None:
                        break
                    time.sleep(0.0005)
            due = gap(rng) + time.monotonic() if gap else float("inf")
            while not os.path.exists(status):
                now = time.monotonic()
                if now - begun > limit:
                    raise TimeoutError(stacks(nodes) + logs(place))
                if any(node.poll() is not None for node in nodes) and not os.path.exists(status):
                    time.sleep(0.1)
                    if not os.path.exists(status):
                        raise RuntimeError("a process ended by itself\n" + logs(place))
                if now > look:
                    peak = max(peak, held(nodes))
                    look = now + 0.5
                if now < due:
                    time.sleep(min(0.002, due - now))
                    continue
                if not all(member(place, at, nodes[at]) for at in range(COUNT)):
                    late += 1
                    due = now + 0.002
                    continue
                victim = rng.randrange(COUNT)
                nodes[victim].send_signal(signal.SIGKILL)
                nodes[victim].wait()
                kills.append(round(now - begun, 3))
                nodes[victim] = start(khipu, program, place, victim, False)
                due = now + gap(rng)
            took = time.monotonic() - begun
            for node in nodes:
                try:
                    node.wait(5)
                except subprocess.TimeoutExpired:
                    pass
            with open(os.path.join(place, "out"), "rb") as file:
                out = file.read()
            with open(status) as file:
                code = file.read()
            return took, out, code, kills, late, peak, logs(place)
        finally:
            for node in nodes:
                if node.poll() is None:
                    node.kill()
                    node.wait()


def stacks(nodes):
    if not os.environ.get("SHOW"):
        return ""
    found = [subprocess.run(["sample", str(node.pid), "1"], capture_output=True, text=True) for node in nodes]
    return "\n".join(one.stdout for one in found)


def logs(place):
    text = ""
    for node in range(COUNT):
        try:
            with open(os.path.join(place, f"log{node}"), errors="replace") as file:
                text += file.read()
        except FileNotFoundError:
            pass
    return text


def plain(khipu, program):
    begun = time.monotonic()
    done = subprocess.run([khipu, program], stdin=subprocess.DEVNULL, capture_output=True)
    error = done.stderr.decode() if done.returncode else ""
    return time.monotonic() - begun, done.stdout, (done.returncode, error.strip())


def main():
    base, cluster, how, times, seed, *programs = sys.argv[1:]
    rng = random.Random(int(seed))
    gap = {
        "calm": None,
        "second": lambda rng: 1.0,
        "random": lambda rng: rng.uniform(0.05, 0.6),
    }[how]
    limit = float(os.environ.get("LIMIT", 400))
    for program in programs:
        name = os.path.basename(program)
        bases, tooks, killed, wrong, backs, late, peak = [], [], 0, 0, [], 0, 0
        want = None
        for _ in range(int(times)):
            took, out, code = plain(base, program)
            bases.append(took)
            want = want or (out, code)
            took, out, status, kills, waits, held_now, text = run(cluster, program, gap, rng, limit)
            tooks.append(took)
            killed += len(kills)
            late += waits
            peak = max(peak, held_now)
            backs += [float(ms) for part in re.findall(r"back ms \[(.*?)\]", text) for ms in part.split()]
            code, error = status.split("\n", 1)
            if (out, (int(code), error.strip())) != want:
                wrong += 1
                print("WRONG", name, out[-200:], status, kills)
            if os.environ.get("SHOW"):
                print(text)
        bases.sort()
        tooks.sort()
        middle = len(bases) // 2
        print(
            f"{name} {how}: khipu {bases[middle]:.2f} s ({bases[0]:.2f}-{bases[-1]:.2f}), "
            f"{COUNT} processes {tooks[middle]:.2f} s ({tooks[0]:.2f}-{tooks[-1]:.2f}), "
            f"{tooks[middle] / bases[middle]:.2f}x, {killed} kills, {wrong} of {times} wrong, "
            f"{late} waits for a process to be back, back in ms {sorted(backs)[len(backs) // 2] if backs else '-'}, "
            f"at most {peak:.0f} MB together",
            flush=True,
        )


main()
