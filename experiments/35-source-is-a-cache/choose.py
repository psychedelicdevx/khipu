import os
import re
import sys

here = os.path.dirname(os.path.abspath(__file__))
folder = sys.argv[1]
WORDS = {"number", "bool", "string", "list", "fn", "any"}
RANDOM = {"Math.random_int", "Auth.hash", "Auth.token"}
ONE_ANSWER = {"Auth.verify"}
OWN_NAME = {"bytes": "bytes_from"}


def read(*path):
    with open(os.path.join(here, *path)) as file:
        return file.read()


def pieces(text):
    parts = [part.strip() for part in re.split(r"(?m)^(?=fn )", text) if part.strip()]
    return {re.match(r"fn (\w+)", part)[1]: part for part in parts}


every, chosen, owner = 0, [], None
for line in read("..", "..", "src", "prelude.kp").splitlines():
    if found := re.match(r"struct (\w+)", line):
        owner = found[1]
    elif line == "}":
        owner = None
    head = re.match(r"\s*fn ([\w#]+)(<[^>]*>)?\((.*)\)(?: -> (.*?))?(?: uses \w+)?(?: \{)?$", line)
    if not head or line.lstrip().startswith("return"):
        continue
    every += 1
    name, own, params, result = head.groups()
    full = f"{owner}.{name}" if owner else name
    known = WORDS | set(re.findall(r"\w+", own or ""))
    types = [text for _, text in re.findall(r"(\w+): (.*?)(?=, \w+: |$)", params)]
    words = {word for text in types for word in re.findall(r"\w+", text)}
    plain = [text for text in types if text == "any"]
    results = set(re.findall(r"\w+", result or ""))
    if " uses " in line or not types or not result or "self" in params.split(", ") or plain:
        continue
    if not words <= known or not results <= known | {"bytes"} or full in RANDOM | ONE_ANSWER:
        continue
    flat = full.replace("#", "_").replace(".", "_").lower()
    chosen.append(OWN_NAME.get(full, flat))

written = pieces(read("..", "30-crash-writes-the-fix", "written.kp"))
held = pieces(read("..", "30-crash-writes-the-fix", "held-out-written.kp"))
bodies = pieces(read("..", "18-found-laws", "library.kp"))
held_bodies = pieces(read("..", "30-crash-writes-the-fix", "held-out-library.kp"))
both = {**written, **held, **pieces(read("more-written.kp"))}
both_bodies = {**bodies, **held_bodies, **pieces(read("more-bodies.kp"))}
others = [name for name in held if name not in chosen]
for name, wanted, source in [
    ("written.kp", chosen, both),
    ("bodies.kp", chosen, both_bodies),
    ("held-out-written.kp", others, both),
    ("held-out-bodies.kp", others, both_bodies),
]:
    with open(os.path.join(folder, name), "w") as file:
        file.write("\n\n".join(source[item] for item in wanted) + "\n")
print(f"{every} functions in src/prelude.kp, {len(chosen)} chosen, {len(others)} held out")
print(" ".join(chosen))
print(" ".join(others))
