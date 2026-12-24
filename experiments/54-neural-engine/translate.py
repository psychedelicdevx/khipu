import ast
import random
import struct
import subprocess
import sys

from package import Model

UNIT, BASE, TASKS, LIMIT = 2048, 1024, 100000, 200


class Refused(Exception):
    pass


def kernel(program, name):
    text = subprocess.run([program, "tasks.kp", name], capture_output=True, text=True, check=True).stdout
    return convert(ast.parse(text.splitlines()[1], mode="eval").body)


def convert(node):
    if isinstance(node, ast.List):
        return [convert(item) for item in node.elts]
    if isinstance(node, ast.Call):
        return (node.func.id, *map(convert, node.args))
    if isinstance(node, ast.Name):
        return node.id
    if isinstance(node, ast.UnaryOp):
        return -convert(node.operand)
    return node.value


def evaluate(tree, values):
    kind = tree[0]
    if kind == "Num":
        return int(tree[1])
    if kind == "Local":
        return values[tree[1]]
    if kind == "Arith" and tree[1] != "Div":
        a, b = evaluate(tree[2], values), evaluate(tree[3], values)
        return {"Add": a + b, "Sub": a - b, "Mul": a * b, "Rem": a % b if tree[1] == "Rem" else 0}[tree[1]]
    raise Refused(f"{kind} {tree[1]} in a value")


def names(tree):
    if isinstance(tree, (tuple, list)):
        if tree and tree[0] == "Local":
            return {tree[1]}
        return set().union(*map(names, tree)) if tree else set()
    return set()


class Net:
    def __init__(self):
        self.nodes = []

    def add(self, scale, constant, terms, most):
        terms = {node: factor for node, factor in terms.items() if factor}
        for sign in (1, -1):
            total = sum(max(0, sign * factor) * self.nodes[node]["most"] for node, factor in terms.items()) + max(0, sign * constant)
            assert total <= UNIT, "a sum of more than 2048 units"
        depth = 1 + max(self.nodes[node]["depth"] for node in terms)
        self.nodes.append({"scale": scale, "constant": constant, "terms": terms, "most": most, "depth": depth})
        return len(self.nodes) - 1

    def state(self, most):
        self.nodes.append({"scale": 1, "terms": None, "most": most, "depth": 0})
        return len(self.nodes) - 1

    def whole(self, constant, terms, most):
        return self.add(1, constant, terms, most)

    def step(self, constant, terms):
        return self.add(UNIT, constant, terms, 1)

    def layers(self, results):
        depth, plan, order = max(self.nodes[node]["depth"] for node in results), [], results
        for level in range(depth, 0, -1):
            before = []
            for node in order:
                item = self.nodes[node]
                before += [node] if item["depth"] < level else list(item["terms"])
            before = [node for node, item in enumerate(self.nodes) if item["terms"] is None] if level == 1 else list(dict.fromkeys(before))
            weights, bias = [], []
            for node in order:
                item = self.nodes[node]
                through = item["depth"] < level
                terms = {node: 1} if through else item["terms"]
                own = 1 if through else item["scale"]
                weights.append([
                    0.0 if source not in terms else 1.0 if through else own * terms[source] / (UNIT if self.nodes[source]["scale"] == UNIT else 1)
                    for source in before])
                bias.append(0.0 if through else own * item["constant"] / UNIT)
            plan.append((weights, bias))
            order = before
        return plan[::-1]


def exclusive(net, plus, minus, most):
    terms = plus | {node: -factor for node, factor in minus.items()}
    depth = 1 + max(net.nodes[node]["depth"] for node in terms)
    net.nodes.append({"scale": 1, "constant": 0, "terms": terms, "most": most, "depth": depth})
    return len(net.nodes) - 1


def add_modulo(net, a, b, modulus):
    pairs = [{node: 1 for node in pair if node is not None} for pair in zip(a, b + [None] * (len(a) - len(b)))]
    minus = lambda terms: {node: -factor for node, factor in terms.items()}
    if len(a) == 1:
        total = net.whole(0, pairs[0], 2 * modulus - 2)
        wraps = net.step(1 - modulus, pairs[0])
        return [net.whole(0, {total: 1, wraps: -modulus}, modulus - 1)]
    top, rest = divmod(modulus, BASE)
    low, high = net.whole(0, pairs[0], 2046), net.whole(0, pairs[1], 2 * top)
    below = [net.step(top + n, minus(pairs[1])) for n in (-1, 0, 1)]
    over, after = net.step(1 - BASE, pairs[0]), net.step(1 - BASE - rest, pairs[0])
    under = net.step(rest, minus(pairs[0]))
    wraps = net.step(1, {low: 1, below[2]: -rest, below[1]: -BASE, below[0]: rest - BASE})
    carry = net.step(-4, {over: 4, below[0]: 2, below[1]: 1, after: -1})
    late, borrow = net.step(0, {after: 1, below[0]: -1}), net.step(0, {under: 1, below[2]: -1})
    return [
        exclusive(net, {low: 1, borrow: BASE}, {wraps: rest, carry: BASE, late: BASE}, BASE - 1),
        exclusive(net, {high: 1, carry: 1, late: 1}, {wraps: top, borrow: 1}, top),
    ]


def add_plain(net, a, b, most):
    pairs = [{node: 1 for node in pair if node is not None} for pair in zip(a, b + [None] * (len(a) - len(b)))]
    if len(a) == 1:
        return [net.whole(0, pairs[0], most)]
    low, high, over = net.whole(0, pairs[0], 2046), net.whole(0, pairs[1], most // BASE), net.step(1 - BASE, pairs[0])
    return [net.whole(0, {low: 1, over: -BASE}, BASE - 1), net.whole(0, {high: 1, over: 1}, most // BASE)]


def digits(most):
    count = 1 if most < BASE else 2
    if most >= BASE * BASE:
        raise Refused(f"a whole number up to {most}, above two digits of 1,024")
    return count


class Loop:
    def __init__(self, body):
        *self.before, loop, last = body
        if loop[0] != "While" or last[0] != "Return":
            raise Refused("not one while loop between plain statements")
        self.updates = {}
        for statement in loop[2]:
            if statement[0] != "Set" or statement[1] in self.updates or names(statement[2]) & set(self.updates):
                raise Refused(f"a {statement[0]} in the loop")
            self.updates[statement[1]] = statement[2]
        self.last = last[1]
        test = loop[1]
        steps = {v: e[3][1] for v, e in self.updates.items() if e[:3] == ("Arith", "Add", ("Local", v)) and e[3][0] == "Num"}
        if test[:3] != ("Compare", "Lt", "Num") or test[3][0] != "Local" or steps.get(test[3][1]) != 1 or names(test[4]) & set(self.updates):
            raise Refused("the number of turns is not known before the loop")
        self.counter, self.limit = test[3][1], test[4]
        self.starts = []
        for seed in range(1, TASKS + 1):
            values = {0: seed}
            for statement in self.before:
                values[statement[1]] = evaluate(statement[2], values)
            self.starts.append(values)
        self.turns = [max(0, evaluate(self.limit, values) - values[self.counter]) for values in self.starts]
        self.net, self.channels, self.results = Net(), [], []
        self.numbers, self.mask = {}, None
        if min(self.turns) != max(self.turns):
            self.masked()
        for variable, tree in self.updates.items():
            if variable != self.counter:
                self.update(variable, tree)

    def input(self, items, most):
        nodes = []
        for place in range(digits(most)):
            nodes.append(self.net.state(min(most // BASE**place, BASE - 1)))
            self.channels.append([item // BASE**place % BASE for item in items])
        return nodes

    def keep(self, nodes, results):
        self.results += list(zip(nodes, results))

    def masked(self):
        left = self.input(self.turns, max(self.turns))
        if len(left) > 1:
            raise Refused("more than 1,023 turns")
        self.mask = self.net.step(0, {left[0]: 1})
        self.keep(left, [self.net.whole(0, {left[0]: 1, self.mask: -1}, self.net.nodes[left[0]]["most"])])

    def running(self, tree, modulus):
        def degree(tree):
            if tree[0] != "Arith":
                return int(self.counter in names(tree))
            a, b = degree(tree[2]), degree(tree[3])
            return a + b if tree[1] == "Mul" else max(a, b) if tree[1] in ("Add", "Sub") else 9 * max(a, b)
        if names(tree) & (set(self.updates) - {self.counter}) or degree(tree) > 1:
            raise Refused("a value that is not a sum, and depends on the turn before")
        first, change = [], []
        for values in self.starts:
            now = evaluate(tree, values)
            first.append(now % modulus)
            change.append((evaluate(tree, values | {self.counter: values[self.counter] + 1}) - now) % modulus)
        key = (modulus, tuple(first[:9]), hash(tuple(first)), hash(tuple(change)))
        if key not in self.numbers:
            register = self.input(first, modulus - 1)
            if any(change):
                step = self.input(change, max(change))
                self.keep(step, step)
                self.keep(register, add_modulo(self.net, register, step, modulus))
            else:
                self.keep(register, register)
            self.numbers[key] = register
        return self.numbers[key]

    def update(self, variable, tree):
        modulus = None
        if tree[:2] == ("Arith", "Rem") and tree[3][0] == "Num":
            modulus, tree = int(tree[3][1]), tree[2]
        if tree[:3] != ("Arith", "Add", ("Local", variable)):
            raise Refused("an update that is not a sum")
        more, inner = tree[3], modulus
        if more[:2] == ("Arith", "Rem") and more[3][0] == "Num":
            more, inner = more[2], int(more[3][1])
        if inner is None:
            raise Refused("a sum without a bound on what is added")
        most = modulus - 1 if modulus else max(self.turns) * (inner - 1) + max(values[variable] for values in self.starts)
        total = self.input([values[variable] for values in self.starts], most)
        more = self.running(more, inner)
        if self.mask is not None:
            most_of = lambda node: self.net.nodes[node]["most"]
            more = [self.net.whole(-BASE, {node: 1, self.mask: BASE}, most_of(node)) for node in more]
        self.keep(total, add_modulo(self.net, total, more, modulus) if modulus else add_plain(self.net, total, more, most))
        self.numbers[variable] = total

    def answer(self, values):
        def part(tree):
            if tree[0] == "Arith" and tree[1] == "Add":
                return part(tree[2]) + part(tree[3])
            if tree[0] != "Local":
                raise Refused("a result that is not a sum of variables")
            return [tree[1]]
        return sum(values[self.inputs().index(node)] * BASE**place for v in part(self.last) for place, node in enumerate(self.numbers[v]))

    def inputs(self):
        return [node for node, item in enumerate(self.net.nodes) if item["terms"] is None]

    def plan(self):
        after = dict(self.results)
        return self.net.layers([after[node] for node in self.inputs()])


def simulate(loop, plan, tasks):
    for task in tasks:
        state = [channel[task] / UNIT for channel in loop.channels]
        for _ in range(max(loop.turns)):
            for weights, bias in plan:
                after = []
                for row, b in zip(weights, bias):
                    parts = [w * x for w, x in zip(row, state)] + [b]
                    assert all(sum(max(0, sign * part) for part in parts) <= (UNIT if max(map(abs, [*row, b])) > 1 else 1) for sign in (1, -1))
                    after.append(min(1, max(0, sum(parts))))
                state = after
        values = dict(loop.starts[task])
        for _ in range(loop.turns[task]):
            values |= {v: evaluate(tree, values) for v, tree in loop.updates.items()}
        assert loop.answer([x * UNIT for x in state]) == evaluate(loop.last, values), task


def build(loop, plan, folder, height, width):
    turns = max(loop.turns)
    each = next(n for n in range(min(turns, LIMIT // len(plan)), 0, -1) if turns % n == 0)
    model = Model()
    x = model.input("before", [1, len(loop.channels), height, width])
    for turn in range(each):
        for n, (weights, bias) in enumerate(plan):
            x = model.conv(x, weights, bias)
            last = "after" if turn == each - 1 and n == len(plan) - 1 else None
            x = model.add("clip", model.shapes[x], x=x, alpha=model.half(0.0), beta=model.half(1.0), name=last)
    model.outputs.append(x)
    model.compile(folder + ".mlpackage")
    with open(folder + ".start", "wb") as file:
        for channel in loop.channels:
            file.write(struct.pack(f"<{TASKS}e", *(item / UNIT for item in channel)))
    return each


def check(loop, name, folder, khipu):
    functions = open("tasks.kp").read().split("fn work(")[0]
    with open(folder + ".kp", "w") as file:
        file.write(f"{functions}for seed in range(1, {TASKS + 1}) {{\n    print({name}(seed))\n}}\n")
    expected = [int(line) for line in subprocess.run([khipu, folder + ".kp"], capture_output=True, text=True, check=True).stdout.split()]
    data = open(folder + ".end", "rb").read()
    channels = [struct.unpack_from(f"<{TASKS}e", data, 2 * TASKS * n) for n in range(len(loop.channels))]
    answers = [loop.answer([channel[task] * UNIT for channel in channels]) for task in range(TASKS)]
    assert len(expected) == TASKS
    print(f"{sum(a != b for a, b in zip(answers, expected))} of {TASKS} differ from khipu, the sum is {sum(answers):.0f}")


if __name__ == "__main__":
    program, name, folder, height, width, runner, khipu = *sys.argv[1:4], *map(int, sys.argv[4:6]), *sys.argv[6:8]
    try:
        loop = Loop(kernel(program, name))
    except Refused as why:
        sys.exit(f"{name}: refused, {why}")
    plan = loop.plan()
    random.seed(54)
    simulate(loop, plan, [0, TASKS - 1, *random.sample(range(TASKS), 6)])
    each = build(loop, plan, folder, height, width)
    turns = max(loop.turns)
    print(f"{name}: {len(plan)} layers a turn, {[len(bias) for _, bias in plan]} channels, {each} turns a model, "
          f"{100 * (1 - sum(loop.turns) / turns / TASKS):.0f}% of the turns wasted", flush=True)
    subprocess.run([runner, folder, str(turns // each), "2", "keep"], check=True)
    check(loop, name, folder, khipu)
