import collections, ctypes, json, os, random, re, struct, subprocess, sys, tempfile, threading
import xml.etree.ElementTree as xml

import day

binary, what, connections, count, kept = os.path.abspath(sys.argv[1]), sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
FEWER = "delete from notes where id in (select id from (select id, row_number() over (partition by user_id order by id) n from notes) kept where n > 10)"


def counts(pid):
    raw = ctypes.create_string_buffer(96)
    assert day.libc.proc_pidinfo(pid, 4, ctypes.c_uint64(0), raw, 96) == 96
    return struct.unpack("6Q12i", raw.raw)[12:15]


def short(name):
    if not name.startswith("_R"):
        return name
    parts, at = [], 0
    while found := re.compile(r"(\d+)_?").search(name, at):
        size, start = int(found[1]), found.end()
        word = name[start : start + size]
        if 1 < size == len(word) and re.fullmatch(r"\w+", word):
            parts.append(word)
            at = start + size
        else:
            at = found.end()
    return "::".join(parts)


def watch(pid):
    recording = subprocess.Popen(["xctrace", "record", "--template", "Time Profiler", "--attach", str(pid), "--output", trace],
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    while "stop the recording" not in recording.stdout.readline():
        assert recording.poll() is None
    over = threading.Event()

    def trim():
        while not over.wait(0.3):
            day.psql(FEWER)

    trimmer = threading.Thread(target=trim)
    if what == "day":
        trimmer.start()
    before = counts(pid)

    def finish():
        for name, first, last in zip(["mach calls", "unix calls", "switches"], before, counts(pid)):
            print(f"{what} {connections} {name} for each request {(last - first) / count:.2f}")
        over.set()
        if what == "day":
            trimmer.join()
        recording.send_signal(2)
        recording.communicate(timeout=120)

    return finish


with tempfile.TemporaryDirectory() as folder, day.services():
    trace = os.path.join(folder, "day.trace")
    if what == "day":
        requests = day.day(count, 1, False)
    else:
        draw = random.Random(2)
        requests = [day.request(what, draw, turn) for turn in range(count)]
    used, _, _ = day.run(binary, "backend", requests, connections, watch)
    text = subprocess.run(["xctrace", "export", "--input", trace, "--xpath", '/trace-toc/run[@number="1"]/data/table[@schema="time-profile"]'],
                          capture_output=True, check=True).stdout
known, stacks = {}, collections.Counter()
for row in xml.fromstring(text).iter("row"):
    for node in row.iter():
        if "id" in node.attrib:
            known[node.get("id")] = node
    find = lambda node: known[node.get("ref")] if "ref" in node.attrib else node
    stack = row.find("tagged-backtrace")
    if stack is None:
        stacks[("no stack",)] += 1
        continue
    frames = []
    for frame in find(stack).iter("frame"):
        frame = find(frame)
        place = frame.find("binary")
        place = "" if place is None else find(place).get("name")
        frames.append(f"{'' if place.startswith('khipu') else place + '!'}{short(frame.get('name'))}")
    stacks[tuple(frames)] += 1
print(f"{what} {connections} {used:.1f} us for each request while sampled, {sum(stacks.values())} samples of running threads")
json.dump([[number, stack] for stack, number in stacks.most_common()], open(kept, "w"))
