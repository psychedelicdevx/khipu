import re
import subprocess
import sys

HOST = re.compile(r"\b(print|send|receive|spawn|push|channel|read|write|sleep|open|fetch|serve|assert|error|random|input|time|now)\b\(")
TEXT = re.compile(r'"')
MEMORY = re.compile(r"\w\[|[A-Za-z_)\]]\.\w")
CALL = re.compile(r"\b(?!while\b|for\b|if\b|range\b|and\b|or\b|not\b|floor\b)([a-z_]\w*)\s*\(")
FRACTION = re.compile(r"/|\b\d+\.\d")
LOOP = re.compile(r"^\s*(for|while)\b")


def loops(path):
    lines = open(path).read().splitlines()
    for start, line in enumerate(lines):
        if not LOOP.match(line):
            continue
        depth, end = 0, start
        while True:
            bare = re.sub(r'"[^"]*"', '""', lines[end])
            depth += bare.count("{") - bare.count("}")
            if depth <= 0:
                break
            end += 1
        yield start + 1, lines[start:end + 1]


def reason(body):
    text = "\n".join(body)
    for name, pattern in (("host call or channel", HOST), ("text", TEXT), ("list, record or method", MEMORY), ("call", CALL), ("fraction", FRACTION)):
        if pattern.search(text):
            return name
    return "numbers only"


if __name__ == "__main__":
    files = [name for name in subprocess.run(["git", "ls-files", *sys.argv[1:]], capture_output=True, text=True).stdout.split() if name.endswith(".kp")]
    counts = {}
    for path in files:
        for line, body in loops(path):
            why = reason(body)
            counts[why] = counts.get(why, 0) + 1
            if why in ("numbers only", "fraction", "call"):
                print(f"{path}:{line} [{why}]", " ; ".join(part.strip() for part in body)[:230])
    print(sum(counts.values()), counts)
