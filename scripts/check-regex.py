#!/usr/bin/env python3
"""Compares Regex with Python's re on random patterns: python3 scripts/check-regex.py [count] [seed]"""

import json
import os
import random
import re
import subprocess
import sys
import tempfile
import warnings
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KHIPU = os.environ.get("KHIPU", str(ROOT / "target" / "release" / "khipu"))

PROGRAM = """
for case in Json.parse(File.read(Process.args()[0])) {
    let regex = Regex.compile(case.pattern)
    let found = []
    for one in regex.find_all(case.text) {
        push(found, [one.start, one.end, one.groups])
    }
    let first = regex.find(case.text)
    print(Json.stringify([regex.matches(case.text), first?.start, first?.groups, found, regex.split(case.text), regex.replace(case.text, "<$0>")]))
}
"""

ATOMS = ["a", "b", "c", "ab", "é", "É", "σ", "-", " ", "1", ".", r"\w", r"\W", r"\s", r"\S", r"\n", r"\.",
         "[ab]", "[^a]", "[a-c1-3]", r"[^\w]", r"[\s-]", "[é-ü]", "(?i:a)", "(?i:É)", "(?i:[a-c])", "(?s:.)"]
PLACES = ["^", "$", r"\b", r"\B", "(?m:^)", "(?m:$)"]
COUNTS = ["*", "+", "?", "{2}", "{1,2}", "{2,}", "{0,3}"]
LETTERS = list("aabbcAé1- \n.σςÉü_")


def pattern(dice, depth):
    kind = dice.random()
    if depth == 0 or kind < 0.15:
        return dice.choice(ATOMS)
    if kind < 0.5:
        return "".join(pattern(dice, depth - 1) for _ in range(dice.randint(2, 3)))
    if kind < 0.7:
        inner = pattern(dice, depth - 1)
        shape = dice.choice(["(?:%s)", "(%s)"])
        return shape % inner + dice.choice(COUNTS) + dice.choice(["", "", "?"])
    if kind < 0.8:
        return "(%s)" % pattern(dice, depth - 1)
    if kind < 0.93:
        return "(?:%s|%s)" % (pattern(dice, depth - 1), pattern(dice, depth - 1))
    return dice.choice(PLACES)


def loops_on_nothing(tree):
    for op, value in tree:
        name = str(op)
        if name in ("MAX_REPEAT", "MIN_REPEAT"):
            if value[2].getwidth()[0] == 0 or loops_on_nothing(value[2]):
                return True
        elif name == "SUBPATTERN" and loops_on_nothing(value[3]):
            return True
        elif name == "BRANCH" and any(loops_on_nothing(branch) for branch in value[1]):
            return True
    return False


def expected(regex, text):
    first = regex.search(text)
    found = [[m.start(), m.end(), [m.group(), *m.groups()]] for m in regex.finditer(text)]
    if any(start == end for start, end, _ in found):
        found = None
    return [first is not None, first and first.start(), first and [first.group(), *first.groups()], found,
            found and re.split(re.sub(r"(?<!\\)\((?!\?)", "(?:", regex.pattern), text),
            found and regex.sub(r"<\g<0>>", text)]


def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 5000
    dice = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    warnings.simplefilter("ignore")
    cases, answers = [], []
    while len(cases) < count:
        source = pattern(dice, 4)
        theirs = re.compile(source.replace("(?m:$)", "\0").replace("$", r"\Z").replace("\0", "(?m:$)"))
        if loops_on_nothing(re._parser.parse(theirs.pattern)):
            continue
        for _ in range(3):
            text = "".join(dice.choice(LETTERS) for _ in range(dice.randint(0, 14)))
            cases.append({"pattern": source, "text": text})
            answers.append(expected(theirs, text))
    with tempfile.TemporaryDirectory() as folder:
        program, data = Path(folder, "main.kp"), Path(folder, "cases.json")
        program.write_text(PROGRAM)
        data.write_text(json.dumps(cases))
        run = subprocess.run([KHIPU, str(program), str(data)], capture_output=True, text=True)
    lines = run.stdout.splitlines()
    if run.returncode or len(lines) != len(cases):
        sys.exit(f"khipu stopped after {len(lines)} of {len(cases)} cases: {run.stderr}")
    wrong = 0
    for case, answer, line in zip(cases, answers, lines):
        got = json.loads(line)
        pairs = [(ours, theirs) for ours, theirs in zip(got, answer)]
        if any(ours != theirs for ours, theirs in pairs[:3]) or (
            answer[3] and any(ours != theirs for ours, theirs in pairs[3:])
        ):
            wrong += 1
            if wrong <= 10:
                print(f"{case['pattern']!r} on {case['text']!r}\n  khipu  {got}\n  python {answer}")
    if wrong:
        sys.exit(f"{wrong} of {len(cases)} cases differ")
    print(f"{len(cases)} cases agree with Python")


main()
