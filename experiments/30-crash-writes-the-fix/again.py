import json
import os
import re
import subprocess
import sys
import tempfile

khipu, originals, judged = sys.argv[1:]
bodies = {re.match(r"fn (\w+)", text)[1]: text.strip() for text in re.split(r"(?m)^(?=fn )", open(originals).read()) if text}
source, claimed, asked = [], {}, []
for line in open(judged):
    row = json.loads(line)
    if not row.get("shown"):
        continue
    name = row["name"]
    head = bodies[name].split(" {")[0]
    if "fn(" in head:
        continue
    generic = "<T>" if "<T>" in head else ""
    params = re.search(r"\((.*)\) ->", head)[1]
    pairs = re.findall(r"(\w+): (list)?", params)
    args = ", ".join(f"{word}.slice(0, {word}.len())" if is_list else word for word, is_list in pairs)
    source += [
        bodies[name],
        head.replace(f"fn {name}", f"fn {name}_found", 1) + " " + row["shown"][0]["body"],
        f"fn {name}_same{generic}({params}) -> bool\n    ensures result\n{{\n    return \"${{{name}({args})}}\" == \"${{{name}_found({args})}}\"\n}}",
    ]
    claimed[name] = row.get("right_at") == 1
with tempfile.TemporaryDirectory() as folder:
    path = os.path.join(folder, "main.kp")
    with open(path, "w") as file:
        file.write("\n\n".join(source))
    done = subprocess.run([khipu, "test", "--json", path], capture_output=True, text=True)
for line in map(json.loads, done.stdout.splitlines()):
    name = line.get("function", "").removesuffix("_same")
    if name in claimed:
        message = (line.get("error") or {}).get("message", "")
        asked.append(name)
        if (line["passed"] is True) != claimed[name]:
            print(f"{name}: right by the judge {claimed[name]}, khipu test says {line['passed']} {line.get('call', '')} {message}")
print(f"{len(asked)} of {len(claimed)} suggestions called again by khipu test, {sum(claimed.values())} of them right by the judge")
