"""documents.py <folder>

Writes the five documents of experiment 42 as <folder>/<name>.json."""

import json
import os
import random
import sys

random.seed(42)
WORDS = "cotton loom warp weft shuttle spindle heddle selvage bobbin treadle skein carder".split()
ODD = ["é", "ñ", "織", "🧶", "ß"]


def prose(size, other=None):
    words = []
    left = size
    while left > 0:
        word = random.choice(WORDS)
        if other and random.random() < 0.1:
            word = random.choice(other)
        words.append(word)
        left -= len(word) + 1
    return " ".join(words)


def person(i):
    return {"id": i, "name": f"person {i}", "active": i % 2 == 0, "tags": ["a", "b", i], "parent": None}


def chain(levels):
    value = None
    for level in range(levels):
        value = {"level": level, "next": value, "label": "node"}
    return value


def string(i):
    return prose(4096, [['"yarn"', "one\ntwo", "tab\there"], ODD, None, None, None][i % 5])


def number(i):
    return random.randrange(100_000) if i % 2 else round(random.uniform(-1000, 1000), random.randrange(1, 12))


documents = {
    "records": [person(i) for i in range(20_000)],
    "deep": [chain(100) for _ in range(400)],
    "strings": [string(i) for i in range(500)],
    "numbers": [[number(i) for i in range(1_000)] for _ in range(200)],
    "body": {
        "name": "ada lovelace",
        "email": "ada@example.com",
        "password": "correct horse battery staple",
        "age": 36,
        "newsletter": False,
        "address": {"street": "12 St James's Square", "city": "London", "zip": "SW1Y 4JH", "country": "GB"},
    },
}
for name, value in documents.items():
    with open(os.path.join(sys.argv[1], name + ".json"), "w") as out:
        json.dump(value, out, ensure_ascii=False, separators=(",", ":"))
