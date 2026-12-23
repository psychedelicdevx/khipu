import json
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
KHIPU = os.path.abspath(sys.argv[1])
ROADMAP = ("commutative", "associative", "idempotent", "undoes_itself", "linear", "ignores_order")


def functions(text):
    found = {}
    for block in re.split(r"(?m)^(?=fn )", text):
        if block.startswith("fn "):
            found[re.match(r"fn (\w+)", block).group(1)] = block.strip()
    return found


def run(source, *words):
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "main.kp")
        with open(path, "w") as file:
            file.write(source)
        done = subprocess.run([KHIPU, *words, path], capture_output=True, text=True, timeout=500)
    return done.stdout, done.stderr


def failures(source):
    out, err = run(source, "test", "--json")
    lines = [json.loads(line) for line in out.splitlines()]
    if err or not lines or any("file" in line and "function" not in line for line in lines):
        sys.exit(f"the file did not load:\n{out[:500]}{err[:500]}\n{source[:300]}")
    return {line["function"] for line in lines if line.get("passed") is False}


library = functions(open(os.path.join(HERE, "library.kp")).read())
broken = functions(open(os.path.join(HERE, "broken.kp")).read())
assert library.keys() == broken.keys()

if len(sys.argv) > 2:
    out = open(sys.argv[2]).read()
else:
    out, err = run("\n\n".join(library.values()), "laws")
    if err:
        sys.exit(err)
laws = {name: law for name, law in functions(re.sub(r"(?m)^//.*$", "", out)).items()}
owner = {law: max((f for f in library if law.startswith(f + "_")), key=len) for law in laws}

twins = []
for name in library:
    head = library[name].split("{")[0]
    generic = re.match(r"fn \w+(<T>)?", head).group(1) or ""
    params = re.search(r"\((.*)\) ->", head).group(1)
    args = ", ".join(re.findall(r"(\w+):", params))
    twins.append(broken[name].replace(f"fn {name}", f"fn {name}_broken", 1))
    twins.append(f"fn {name}_same{generic}({params}) -> bool\n    ensures result\n{{\n    return {name}({args}) == {name}_broken({args})\n}}")
differ = failures("\n\n".join([*library.values(), *twins]))
print("breakages the random calls cannot tell from the original:", [n for n in library if f"{n}_same" not in differ])
print("laws that fail on the unbroken library:", sorted(failures("\n\n".join([*library.values(), *laws.values()]))))

caught, by_roadmap = [], []
for name in library:
    mine = {law for law in laws if owner[law] == name}
    fails = failures("\n\n".join([broken[name], *(laws[law] for law in laws if law in mine)]))
    caught += [name] if fails else []
    by_roadmap += [name] if any(word in law[len(name):] for law in fails for word in ROADMAP) else []
    print(f"{name}: {len(mine)} laws, " + (f"caught by {', '.join(sorted(law[len(name) + 1:] for law in fails))}" if fails else "not caught"))
print(f"{len(laws)} laws for {len(set(owner.values()))} of {len(library)} functions")
print(f"caught {len(caught)} of {len(library)}, by the six roadmap laws alone {len(by_roadmap)}")
