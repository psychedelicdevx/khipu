#!/usr/bin/env python3
"""Compare the rules of reference/11-grammar.md with the parser.

Every program in the repository, and damaged copies of them, must be accepted by both or by neither.
A program that breaks one of the limits listed at the end of the page is left out.
Usage: check-grammar.py [damaged copies] [seed]
"""

import random
import re
import subprocess
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KHIPU = ROOT / "target" / "release" / "khipu"
PAGE = ROOT / "reference" / "11-grammar.md"
KEYWORDS = set("break continue else enum false fn for if import in let match none return struct true while".split())
OPENED = {"arguments", "index", "list", "map", "group", "record", "block", "arm", "receiver"}
SYMBOL = re.compile(r"\.\.=|\.\.|\|>|\?\?|\?\.|==|!=|<=|>>=|<<=|>>|<<|>=|&&|\|\||->|=>|[-+*/%&|^]=|[-+*/%&|^~<>!=?()\[\]{},:.]")
NAME = re.compile(r"[^\W\d]\w*")
DIGITS = "[0-9](?:_?[0-9])*"
NUMBER = re.compile(rf"(?:0x[0-9a-fA-F](?:_?[0-9a-fA-F])*|0o[0-7](?:_?[0-7])*|0b[01](?:_?[01])*|{DIGITS}(?:\.(?!\.)(?:{DIGITS})?)?(?:[eE][-+]?{DIGITS})?)(?!\w|\.(?!\.))")
RULE = re.compile(r'\(\*.*?\*\)|"([^"]+)"|([a-z]+)|([=;|(){}\[\]])', re.S)
BEYOND = re.compile(
    r"can only be used|can only be written|listed twice|defined twice|start with a capital letter"
    r"|costs can only add|unknown effect|nested more than|cannot be a type|expects [0-9]+ types?,"
    r"|is missing on one side|taken apart here|nothing fits the range"
)


def rules(text):
    source = "\n".join(re.findall(r"^```ebnf\n(.*?)^```", text, flags=re.M | re.S))
    words = [match.groups() for match in RULE.finditer(source) if any(match.groups())]
    at = 0

    def choice(end):
        nonlocal at
        options, parts = [], []
        while True:
            text, rule, sign = words[at]
            at += 1
            if text:
                parts.append(("text", text))
            elif rule:
                parts.append(("rule", rule))
            elif sign == "|":
                options.append(("all", parts))
                parts = []
            elif sign == end:
                return ("any", [*options, ("all", parts)])
            else:
                kind, close = {"(": ("any", ")"), "[": ("maybe", "]"), "{": ("many", "}")}[sign]
                inner = choice(close)
                parts.append(inner if kind == "any" else (kind, inner))

    found = {}
    while at < len(words):
        name = words[at][1]
        at += 2
        assert name not in found, f"the rule {name} is written twice"
        found[name] = choice(";")
    return found


class Broken(Exception):
    pass


STRING = re.compile(r'r?("""|")')
ESCAPE = re.compile(r'\\(?:[nrt0"\\$]|u\{[0-9a-fA-F]+\})')


def string(text, at):
    opened = STRING.match(text, at)
    raw, quotes = text[at] == "r", opened[1]
    codes, start = [], opened.end()
    rows = len(quotes) == 3 and re.compile(r"[ \t]*\r?\n").match(text, start)
    end = start
    while True:
        if end >= len(text) or text[end] == "\n" and not rows:
            raise Broken
        if text.startswith(quotes, end):
            if rows:
                *lines, margin = re.split(r"\r?\n", text[rows.end() - 1 : end])[1:]
                if margin.strip(" \t") or any(line.strip(" \t") and not line.startswith(margin) for line in lines):
                    raise Broken
            return codes, end + len(quotes)
        if text[end] == "\\" and not raw:
            escape = ESCAPE.match(text, end)
            if not escape:
                raise Broken
            end = escape.end()
        elif text.startswith("${", end) and not raw:
            start, depth = end + 2, 1
            end = start
            while depth:
                if end >= len(text) or text[end] == "\n":
                    raise Broken
                if text[end] == '"':
                    raw = text[end - 1] == "r" and not re.match(r"\w", text[end - 2])
                    closed = string(text, end - raw)[1]
                    if "\n" in text[end:closed]:
                        raise Broken
                    end, raw = closed, False
                    continue
                depth += {"{": 1, "}": -1}.get(text[end], 0)
                end += 1
            codes.append(text[start : end - 1])
        else:
            end += 1


def comment(text, at):
    depth = 0
    for mark in re.compile(r"/\*|\*/").finditer(text, at):
        depth += 1 if mark[0] == "/*" else -1
        if depth == 0:
            return mark.end()
    raise Broken


def tokens(text):
    found, at = [], 0
    while at < len(text):
        if text[at] in " \t\r":
            at += 1
        elif text[at] == "\n":
            found.append(("newline", "\n"))
            at += 1
        elif text.startswith("//", at) or at == 0 and text.startswith("#!"):
            at = text.find("\n", at) if "\n" in text[at:] else len(text)
        elif text.startswith("/*", at):
            at = comment(text, at)
        elif STRING.match(text, at):
            codes, end = string(text, at)
            if not all(fits(tokens(code), "expression") for code in codes):
                raise Broken
            found.append(("template" if codes else "string", text[at:end]))
            at = end
        else:
            for kind, pattern in (("number", NUMBER), ("name", NAME), ("sign", SYMBOL)):
                if match := pattern.match(text, at):
                    break
            else:
                raise Broken
            word = match.group()
            found.append(("sign" if word in KEYWORDS else kind, word))
            if word == ">>":
                found.append(("half", ""))
            at = match.end()
    return found


GRAMMAR = rules(PAGE.read_text())


def fits(words, start):
    known = {}

    def match(rule, at, bare):
        kind, what = rule
        if kind == "text" and at < len(words) and (words[at][1] == ">>" or words[at][0] == "half"):
            return {at + 1} if what == ">" else {at + 2} if what == words[at][1] else set()
        if kind == "text":
            return {at + 1} if at < len(words) and words[at][1] == what and words[at][0] in ("sign", "name") else set()
        if kind == "rule":
            return named(what, at, bare)
        if kind == "all":
            ends = {at}
            for part in what:
                ends = {end for start in ends for end in match(part, start, bare)}
            return ends
        if kind == "any":
            if what[0] == ("all", [("rule", "block")]) and words[at : at + 1] == [("sign", "{")]:
                what = what[:1]
            return {end for option in what for end in match(option, at, bare)}
        if kind == "maybe":
            ends = match(what, at, bare)
            if what[1][0][1][-1:] == [("rule", "block")]:
                after = next((word for word in words[at:] if word[0] != "newline"), None)
                if after == ("sign", "{"):
                    return ends
            return ends | {at}
        ends, fresh = {at}, {at}
        while fresh:
            fresh = {end for start in fresh for end in match(what, start, bare)} - ends
            ends |= fresh
        return ends

    def another_clause(at):
        while words[at : at + 1] == [("newline", "\n")]:
            at += 1
        word, after = ([*words[at : at + 2], ("", ""), ("", "")])[:2]
        return word[1] in ("uses", "requires", "ensures", "example") or word[1] == "costs" and after[0] in ("number", "name")

    def named(rule, at, bare):
        if rule in ("name", "number", "newline"):
            return {at + 1} if at < len(words) and words[at][0] == rule else set()
        if rule == "string":
            return {at + 1} if at < len(words) and words[at][0] == "string" else set()
        if rule == "shape" and (at >= len(words) or not words[at][1][:1].isupper()):
            return set()
        if rule == "literal" and (bare or at >= len(words) or not words[at][1][:1].isupper()):
            return set()
        if rule == "primary" and at < len(words) and words[at][0] == "template":
            return {at + 1}
        if rule == "amount" and (at >= len(words) or words[at][0] not in ("number", "name")):
            return set()
        bare = rule == "condition" or bare and rule not in OPENED
        if (rule, at, bare) not in known:
            known[rule, at, bare] = match(GRAMMAR[rule], at, bare)
            if rule == "clauses":
                known[rule, at, bare] = {end for end in known[rule, at, bare] if not another_clause(end)}
        return known[rule, at, bare]

    return len(words) in named(start, 0, False)


def by_the_rules(text):
    try:
        return fits(tokens(text), "program")
    except Broken:
        return False


def by_the_parser(text):
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "main.kp"
        path.write_text(text)
        shown = subprocess.run([KHIPU, "check", path], capture_output=True, text=True, timeout=30).stderr
    found = re.search(r"^error\[K\d+\]: .*", shown, re.M)
    return found and (found.group().startswith("error[K1") or BEYOND.search(found.group())) and found.group()


def programs():
    for path in sorted([*ROOT.glob("examples/**/*.kp"), *ROOT.glob("benchmarks/**/*.kp")]):
        yield str(path.relative_to(ROOT)), path.read_text()
    for path in sorted([*ROOT.glob("book/*.md"), *ROOT.glob("reference/**/*.md")]):
        for number, body in enumerate(re.findall(r"^```js[^\n]*\n(.*?)^```", path.read_text(), flags=re.M | re.S)):
            yield f"{path.relative_to(ROOT)} program {number + 1}", body


def damaged(sources, chance):
    while True:
        try:
            words = [word for _, word in tokens(chance.choice(sources))]
            others = [word for _, word in tokens(chance.choice(sources))]
        except Broken:
            continue
        if not words or not others or len(words) > 400:
            continue
        for _ in range(chance.choice([1, 1, 1, 2])):
            at = chance.randrange(len(words))
            kind = chance.randrange(6)
            if kind == 0 and len(words) > 1:
                del words[at]
            elif kind == 1:
                words.insert(at, words[at])
            elif kind == 2:
                words.insert(at, chance.choice(others))
            elif kind == 3:
                words[at] = chance.choice(others)
            elif kind == 4:
                words.insert(at, "\n")
            else:
                other = chance.randrange(len(words))
                words[at], words[other] = words[other], words[at]
        return " ".join(words)


def compare(what, text):
    said = by_the_parser(text)
    if said and BEYOND.search(said) or by_the_rules(text) == (not said):
        return None
    return f"{what}: {f'the parser rejects it with {said}' if said else 'the parser accepts it'}, the grammar does not agree\n{text}"


def main():
    chance = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    whole = list(programs())
    sources = [text for _, text in whole]
    copies = [("a damaged program", damaged(sources, chance)) for _ in range(int(sys.argv[1]) if len(sys.argv) > 1 else 200)]
    with ThreadPoolExecutor(4) as pool:
        wrong = [found for found in pool.map(lambda one: compare(*one), whole + copies) if found]
    for found in wrong[:20]:
        print(found, "\n")
    print(f"{len(whole)} programs and {len(copies)} damaged ones, {len(wrong)} read differently")
    return bool(wrong)


if __name__ == "__main__":
    sys.setrecursionlimit(100_000)
    threading.stack_size(512 * 1024 * 1024)
    status = []
    worker = threading.Thread(target=lambda: status.append(main()))
    worker.start()
    worker.join()
    sys.exit(status != [False])
