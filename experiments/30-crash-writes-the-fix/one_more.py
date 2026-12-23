import json
import re
import sys

written, judged = sys.argv[1:]
silent = {}
for line in open(judged):
    row = json.loads(line)
    if not row["failing"]:
        silent[row["name"]] = row["breakage"]
for piece in re.split(r"(?m)^(?=fn )", open(written).read()):
    name = re.match(r"(?:fn )?(\w*)", piece)[1]
    if name not in silent:
        continue
    call, result = re.match(r"(.*) should give (.*), gives ", silent[name], re.S).groups()
    if result.startswith("error"):
        print(f"{name}: {call} should stop, which no test can say", file=sys.stderr)
        continue
    value = re.match(r"\{r: (.*?)(, a0: .*)?\}$", result, re.S)[1]
    if size := re.fullmatch(r"<(\d+) bytes>", value):
        call, value = f"{call}.len()", size[1]
    print(f'{piece.strip()}\n\ntest "{name}, one more" {{\n    assert_eq({call}, {value})\n}}\n')
