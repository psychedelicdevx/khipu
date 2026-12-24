"""tree.py <levels> [guard]

Writes the program tree.kp with that many levels of `build` and `walk` put inline into themselves. With `guard`, the
test for the end of the tree is put inline too, in front of each call that is left."""

import sys

LEVELS = int(sys.argv[1])
GUARD = sys.argv[2:] == ["guard"]


def build(name, level, pad):
    lines = []
    for side in "lr":
        child = f"{name}{side}"
        lines.append(f"{pad}let {child} = none")
        inside = pad + "    "
        if level == LEVELS:
            if GUARD:
                lines.append(f"{pad}if d{level} != 0 {{\n{inside}{child} = build(d{level})\n{pad}}}")
            else:
                lines[-1] = f"{pad}let {child} = build(d{level})"
            continue
        lines.append(f"{pad}if d{level} != 0 {{")
        lines.append(f"{inside}let d{level + 1} = d{level} - 1")
        lines.append(build(child, level + 1, inside))
        lines.append(f"{inside}{child} = {{ left: {child}l, right: {child}r, value: d{level} }}")
        lines.append(f"{pad}}}")
    return "\n".join(lines)


def walk(node, level, pad):
    lines = []
    for side, field in ("l", "left"), ("r", "right"):
        child = f"{node}{side}"
        inside = pad + "    "
        lines.append(f"{pad}let {child} = {node}.{field}")
        if level < LEVELS:
            lines += [f"{pad}if {child} != none {{", walk(child, level + 1, inside), f"{pad}}}"]
        elif GUARD:
            lines.append(f"{pad}if {child} != none {{\n{inside}total = total + walk({child})\n{pad}}}")
        else:
            lines.append(f"{pad}total = total + walk({child})")
    lines.append(f"{pad}total = total + {node}.value")
    return "\n".join(lines)


print(f"""fn build(d0: number) -> any {{
    if d0 == 0 {{
        return none
    }}
    let d1 = d0 - 1
{build("n", 1, "    ")}
    return {{ left: nl, right: nr, value: d0 }}
}}

fn walk(n: any) -> number {{
    if n == none {{
        return 0
    }}
    let total = 0
{walk("n", 1, "    ")}
    return total
}}

let total = 0
for _ in range(60) {{
    let tree = build(14)
    total = total + walk(tree) + walk(tree)
}}
print(total)""")
