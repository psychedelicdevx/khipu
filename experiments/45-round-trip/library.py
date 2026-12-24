"""usage: library.py <khipu>: changed texts for Json.parse, which stops the program instead of giving none"""
import json
import random
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

from judge import change, quoted

PROGRAM = """
let text = File.read(Process.args()[0])
let back = Json.parse(text)
let again = Json.stringify(back)
print(Json.parse(again) == back && Json.stringify(Json.parse(again)) == again)
"""


def value(r, depth=0):
    kind = r.randrange(5 if depth > 3 else 7)
    if kind < 2:
        return r.choice([0, -0.0, 7, r.getrandbits(60), -r.random(), r.random() * 10.0 ** r.randint(-300, 300)])
    if kind < 4:
        return "".join(r.choice('ab"\\/\n\t\r\u0001\u007fé€😀{}[],: 0e') for _ in range(r.randint(0, 6)))
    if kind == 4:
        return r.choice([None, True, False])
    items = [value(r, depth + 1) for _ in range(r.randint(0, 4))]
    return items if kind == 5 else {str(value(r, 9)): item for item in items}


r = random.Random(45)
seen = Counter()
with tempfile.TemporaryDirectory() as folder:
    program, text = Path(folder, "main.kp"), Path(folder, "text")
    program.write_text(PROGRAM)
    for i in range(2000):
        written = json.dumps(value(r), ensure_ascii=r.random() < 0.5, separators=r.choice([(",", ":"), (", ", ": ")]))
        given = written if i % 4 == 0 else change(written, r)
        text.write_bytes(given.encode())
        done = subprocess.run([sys.argv[1], str(program), str(text)], capture_output=True, text=True)
        answer = done.stdout.strip() or done.stderr.split("\n")[0].split(" at line")[0][:70]
        seen[answer] += 1
        if answer == "false" or "invalid JSON" not in answer and answer != "true":
            print(repr(given), answer)
for answer, times in seen.most_common():
    print(times, answer)
