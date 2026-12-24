import random, sys


PART = """let count = 0
let ready = channel()
spawn(fn() {
    send(ready, 2)
})
let base = receive(ready)
let seen: list<any> = []

struct Stamp {
    at: number,
    names: list<string>,

    fn show(self) -> string {
        count = count + 1
        return self.names.join("-") + "${self.at} ${count}"
    }
}

fn bump(by: number) -> number {
    for i in range(by) {
        count = count + 1
        push(seen, [i, count])
    }
    return count
}

fn tally() -> number {
    let all = 0
    for item in seen {
        all = all + item[1]
    }
    return all + base
}
"""


class Maker:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = 0
        self.tops = []

    def name(self, stem):
        self.n += 1
        return f"{stem}{self.n}"

    def shared_lists(self, say):
        a, b = self.name("a"), self.name("b")
        first = self.r.choice(["[1, 2, 3]", "[true, false]", '["one", "two"]', "range(5)", "[[1], [2]]"])
        item = {"[1": "i * 1.5", "[t": "i % 2 == 0", '["': '"w${i}"', "ra": "i", "[[": "[i, i]"}[first[:2]]
        count = self.r.randint(2, 6)
        return f"""let {a}: any = {first}
let {b} = {a}
for i in range({count}) {{
    push({b}, {item})
    {say(f'"list", i, len({a}), {a} == {b}')}
}}
{a}[0] = {b}[len({b}) - 1]
{say(f"{a}, {b}[0]")}"""

    def cycle(self, say):
        a, b, node = self.name("a"), self.name("b"), self.name("Node")
        self.tops.append(f"struct {node} {{\n    next: any,\n    name: string,\n    seen: list<any>,\n}}")
        return f"""let {a} = {node} {{ next: none, name: "first of the ring", seen: [] }}
let {b} = {node} {{ next: {a}, name: "second of the ring", seen: [] }}
{a}.next = {b}
push({a}.seen, {b}.seen)
push({b}.seen, {a}.seen)
let {a}at: any = {a}
for i in range({self.r.randint(3, 9)}) {{
    {a}at = {a}at.next
    push({a}at.seen, i)
    {say(f"{a}at.name, len({a}.seen), len({a}.seen[0])")}
}}"""

    def record(self, say):
        a = self.name("rec")
        return f"""let {a}: any = {{ me: none, count: 0, text: "a text that is longer" }}
{a}.me = {a}
while {a}.count < {self.r.randint(2, 7)} {{
    {a}.me.me.count = {a}.count + 1
    {say(f"{a}.me.count, {a}.text")}
}}"""

    def closures(self, say):
        make, up, down = self.name("make"), self.name("up"), self.name("down")
        self.tops.append(f"""fn {make}(start: number) -> list<any> {{
    let at = start
    let log: list<any> = []
    return [
        fn(by: number) -> number {{
            at = at + by
            push(log, at)
            return at
        }},
        fn() -> number {{
            at = at - 1
            return at + len(log)
        }},
    ]
}}""")
        return f"""let {up} = {make}({self.r.randint(0, 9)})
let {down} = {up}[1]
for i in range({self.r.randint(2, 6)}) {{
    {say(f"{up}[0](i), {down}()")}
}}"""

    def methods(self, say):
        kind, a = self.name("Box"), self.name("box")
        self.tops.append(f"""struct {kind} {{
    items: list<number>,
    top: number,

    fn put(self, n: number) -> number {{
        push(self.items, n)
        if n > self.top {{
            self.top = n
        }}
        return self.sum() + self.top
    }}

    fn sum(self) -> number {{
        let all = 0
        for item in self.items {{
            all = all + item
        }}
        return all
    }}
}}""")
        return f"""let {a} = {kind} {{ items: [], top: 0 }}
let {a}s = [{a}, {a}, {kind} {{ items: [7], top: 7 }}]
for i in range({self.r.randint(2, 6)}) {{
    {say(f"{a}s[i % 3].put(i * {self.r.randint(1, 9)} % 11), {a}.sum()")}
}}"""

    def enums(self, say):
        kind, build, total = self.name("Chain"), self.name("build"), self.name("total")
        self.tops.append(f"""enum {kind} {{
    Link(any, any),
    One(any),
    End,
}}

fn {build}(n: number) -> any {{
    let chain: any = {kind}.End
    for i in range(n) {{
        chain = {kind}.Link([i, "link ${{i}}"], chain)
    }}
    return chain
}}

fn {total}(chain: any) -> number {{
    let at = chain
    let sum = 0
    while true {{
        match at {{
            {kind}.Link(item, rest) => {{
                sum = sum + item[0]
                at = rest
            }}
            {kind}.One(item) => {{
                return sum + item
            }}
            {kind}.End => {{
                return sum
            }}
        }}
    }}
    return sum
}}""")
        a = self.name("chain")
        return f"""let {a} = {build}({self.r.choice([1, 3, 12, 70, 200])})
let {a}two = {kind}.Link([100], {a})
{say(f"{total}({a}), {total}({a}two), {a}two == {a}")}
{say(f"{total}({kind}.Link([1], {kind}.One(5)))")}"""

    def library(self, say):
        a, n = self.name("words"), self.r.randint(3, 9)
        return f"""let {a} = range({n}).map(fn(i: number) -> string {{
    return "w${{(i * 7) % 5}}-${{i}}"
}})
{say(f'{a}.sort_by(fn(w: string) -> any {{ return w }}).join(" ")')}
{say(f'{a}.filter(fn(w: string) -> bool {{ return !w.starts_with("w0") }}).reduce("", fn(all: string, w: string) -> string {{ return all + w }})')}"""

    def recursion(self, say):
        f = self.name("down")
        self.tops.append(f"""fn {f}(n: number, trail: list<any>) -> number {{
    let mine = [n, trail]
    if n == 0 {{
        return len(trail)
    }}
    push(trail, mine[0])
    let below = {f}(n - 1, trail)
    push(trail, below)
    return below + mine[0] + len(trail)
}}""")
        return say(f"{f}({self.r.choice([2, 5, 90])}, [])")

    def loops(self, say):
        a = self.name("grid")
        return f"""let {a} = 0
for x in range({self.r.randint(2, 4)}) {{
    for y in [x, x + 1, 9] {{
        if y == 9 {{
            break
        }}
        if (x + y) % 3 == 0 {{
            continue
        }}
        {a} = {a} + x * y + 1
        {say(f'"at ${{x}} ${{y}}", {a}')}
    }}
}}"""

    def native(self, say):
        a, f, n = self.name("sum"), self.name("work"), self.r.choice([500, 5000, 60000])
        self.tops.append(f"""fn {f}(n: number, items: list<number>) -> number {{
    let sum = 0
    for i in range(n) {{
        sum = (sum * 31 + items[i % len(items)] + i) % 1000003
        items[i % len(items)] = sum % 17
    }}
    let left = n
    while left > 0 {{
        sum = (sum + left) % 1000003
        left = left - 3
    }}
    return sum
}}""")
        return f"""let {a} = 1
let {a}list = [3, 1, 4, 1, 5]
for i in range(3, {n}) {{
    {a} = ({a} * 7 + i) % 99991
}}
for item in {a}list {{
    {a} = {a} + item
}}
{say(f"{a}, {f}({n}, {a}list), {a}list")}"""

    def tasks(self, say):
        f, work, done = self.name("serve"), self.name("work"), self.name("done")
        self.tops.append(f"""fn {f}(work: channel, done: channel, name: number) {{
    let seen: list<any> = []
    while true {{
        let job = receive(work)
        if job == none {{
            send(done, [0 - 1, len(seen)])
            return
        }}
        push(seen, job)
        let sum = 0
        for n in job.items {{
            sum = sum + n * name * 0 + n
        }}
        send(done, [job.id, sum])
    }}
}}""")
        workers, jobs = self.r.randint(1, 4), self.r.randint(2, 9)
        return f"""let {work} = channel()
let {done} = channel()
for w in range({workers}) {{
    spawn({f}, {work}, {done}, w)
}}
for id in range({jobs}) {{
    let items = range(id + 1)
    send({work}, {{ id: id, items: items, again: items }})
}}
close({work})
let {done}all = [0, 0]
for _ in range({jobs + workers}) {{
    let got = receive({done})
    let side = if_less(got[0])
    {done}all[side] = {done}all[side] + got[1]
}}
{say(f"{done}all")}"""

    def queue(self, say):
        a = self.name("queue")
        return f"""let {a} = channel()
let {a}item = [1, "two"]
for i in range({self.r.randint(1, 5)}) {{
    push({a}item, i)
    send({a}, {{ item: {a}item, same: {a}item, back: {a}, end: false }})
}}
let {a}got = receive({a})
push({a}got.item, "more")
{say(f"{a}got.same, len({a}item)")}
send({a}got.back, {{ item: "through itself", same: 1, end: true }})
close({a})
while true {{
    let next: any = receive({a})
    if next == none {{
        break
    }}
    if next.end {{
        {say("next.item, next.same")}
    }} else {{
        {say("next.item, next.same == next.item")}
    }}
}}"""

    def ping(self, say):
        f, a = self.name("ping"), self.name("line")
        self.tops.append(f"""fn {f}(to: channel, back: channel, left: number) {{
    select {{
        x = receive(to) => send(back, [x, left])
        y = receive(back) => send(back, y)
    }}
    if left > 0 {{
        spawn({f}, to, back, left - 1)
    }}
}}""")
        n = self.r.randint(1, 4)
        return f"""let {a} = channel()
let {a}back = channel()
spawn(fn() {{
    for i in range({n + 1}) {{
        send({a}, "ping ${{i}}")
    }}
}})
let {a}all: list<any> = []
for i in range({n + 1}) {{
    spawn({f}one, {a}, {a}back, i)
}}
for i in range({n + 1}) {{
    push({a}all, receive({a}back))
}}
{say(f"len({a}all), {a}all.map(fn(x: any) -> any {{ return x[0] }}).sorted()")}""" + self.one(f)

    def one(self, f):
        self.tops[-1] = f"""fn {f}one(to: channel, back: channel, name: number) {{
    let never = channel()
    select {{
        x = receive(never) => print("never", x)
        y = receive(to) => send(back, [y, name])
    }}
}}"""
        return ""

    def files(self, say):
        a = self.name("text")
        return f"""for i in range({self.r.randint(2, 6)}) {{
    File.append("added.txt", "line ${{i}} of {a}\\n")
    if i % 2 == 1 {{
        let {a} = File.read("added.txt")
        {say(f"{a}.lines().len()")}
    }}
}}"""

    def module(self, say):
        a = self.name("part")
        if "from" not in "".join(self.tops[:1]):
            self.tops.insert(0, "import { bump, tally, Stamp } from \"part.kp\"")
        return f"""let {a} = [bump(1), tally]
for i in range({self.r.randint(2, 5)}) {{
    push({a}, bump(i))
    let {a}stamp = Stamp {{ at: i, names: ["n", "m"] }}
    {say(f"{a}[2], len({a}), {a}[1](), {a}stamp.show(), {a}stamp.names")}
}}"""

    def ending(self):
        f = self.name("fall")
        kind = self.r.randrange(8)
        if kind == 0:
            self.tops.append(f"fn {f}(n: number, items: list<number>) -> number {{\n    if n == 0 {{\n        return items[9]\n    }}\n    return {f}(n - 1, items) + 1\n}}")
            return f"print({f}({self.r.randint(0, 5)}, [1, 2]))"
        if kind == 1:
            return f"Process.exit({self.r.randint(0, 9)})"
        if kind == 2:
            return 'let quiet = channel()\nprint("waiting")\nprint(receive(quiet))'
        if kind == 3:
            return 'spawn(fn() {\n    let items = [1]\n    print("in a task")\n    print(items[4])\n})\nreceive(channel())'
        if kind == 4:
            return "let last: any = none\nprint(last.name)"
        return 'print("the end")'

    def program(self):
        scenes = [self.module, self.shared_lists, self.cycle, self.record, self.closures, self.methods, self.enums,
                  self.library, self.recursion, self.loops, self.native, self.tasks, self.queue, self.ping, self.files]
        body = []
        for _ in range(self.r.randint(2, 5)):
            where = self.r.randrange(4)
            scene = self.r.choice(scenes)
            if where == 0 and scene != self.files:
                f, out = self.name("scene"), self.name("out")
                code = scene(lambda what: f"send({out}, [{what}])").replace("\n", "\n    ")
                body.append(f"""let {out} = channel()
spawn(fn() {{
    {code}
    close({out})
}})
while true {{
    let said = receive({out})
    if said == none {{
        break
    }}
    print("task", said)
}}""")
            elif where == 1:
                f = self.name("scene")
                code = scene(lambda what: f"print({what})").replace("\n", "\n    ")
                body.append(f"fn {f}() {{\n    {code}\n}}\n{f}()")
            else:
                body.append(scene(lambda what: f"print({what})"))
        body.append(self.ending())
        less = "fn if_less(n: number) -> number {\n    if n < 0 {\n        return 1\n    }\n    return 0\n}"
        return "\n\n".join([less, *self.tops, *body]) + "\n"


if __name__ == "__main__":
    print(Maker(int(sys.argv[1])).program(), end="")
