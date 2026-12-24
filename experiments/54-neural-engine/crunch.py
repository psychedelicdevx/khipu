import sys

from package import Model

MODULUS = 1000003
BASE = 1024
HIGH, LOW = divmod(MODULUS, BASE)
UNIT = 2048
STATE = ["total low", "total high", "product low", "product high", "seed low", "seed high"]


def layer(inputs, rows):
    weights, bias = [], []
    for scale, constant, terms in rows:
        weights.append([scale * terms.get(name, 0) * (1 if name in STEPS else UNIT) / UNIT for name in inputs])
        bias.append(scale * constant / UNIT)
    return weights, bias


STEPS = {f"{who} {step}" for who in ("total", "product") for step in (
    "below 975", "below 976", "below 977", "over", "over after", "under after", "wraps", "carry", "carry after", "borrow after")}


def layers():
    def step(constant, terms):
        return UNIT, constant, terms

    first, second, third = {}, {}, {}
    for who, other in (("total", "product"), ("product", "seed")):
        low, high = {f"{who} low": 1, f"{other} low": 1}, {f"{who} high": 1, f"{other} high": 1}
        minus = lambda terms: {name: -factor for name, factor in terms.items()}
        first |= {
            f"{who} low": (1, 0, low),
            f"{who} high": (1, 0, high),
            f"{who} below 975": step(HIGH - 1, minus(high)),
            f"{who} below 976": step(HIGH, minus(high)),
            f"{who} below 977": step(HIGH + 1, minus(high)),
            f"{who} over": step(1 - BASE, low),
            f"{who} over after": step(1 - BASE - LOW, low),
            f"{who} under after": step(LOW, minus(low)),
        }
        second |= {
            f"{who} low": (1, 0, {f"{who} low": 1}),
            f"{who} high": (1, 0, {f"{who} high": 1}),
            f"{who} wraps": step(1, {
                f"{who} low": 1, f"{who} below 977": -LOW, f"{who} below 976": -BASE, f"{who} below 975": LOW - BASE}),
            f"{who} carry": step(-4, {
                f"{who} over": 4, f"{who} below 975": 2, f"{who} below 976": 1, f"{who} over after": -1}),
            f"{who} carry after": step(0, {f"{who} over after": 1, f"{who} below 975": -1}),
            f"{who} borrow after": step(0, {f"{who} under after": 1, f"{who} below 977": -1}),
        }
        third |= {
            f"{who} low": (1, 0, {
                f"{who} low": 1, f"{who} wraps": -LOW, f"{who} carry": -BASE, f"{who} carry after": -BASE, f"{who} borrow after": BASE}),
            f"{who} high": (1, 0, {
                f"{who} high": 1, f"{who} wraps": -HIGH, f"{who} carry": 1, f"{who} carry after": 1, f"{who} borrow after": -1}),
        }
    seed = {name: (1, 0, {name: 1}) for name in STATE[4:]}
    names, result = STATE, []
    for rows in (first | seed, second | seed, third | seed):
        result.append((names, list(rows), layer(names, list(rows.values()))))
        names = list(rows)
    assert names == STATE
    return result


def check(seeds):
    plan = layers()
    for seed in seeds:
        state = [0.0, 0.0, 0.0, 0.0, seed % BASE / UNIT, seed // BASE / UNIT]
        total = 0
        for i in range(1000):
            for _, names, (weights, bias) in plan:
                after = []
                for name, row, constant in zip(names, weights, bias):
                    parts = [w * x for w, x in zip(row, state)] + [constant]
                    for sign in (1, -1):
                        assert sum(max(0, sign * part) for part in parts) <= (UNIT if name in STEPS else 1), (name, seed, i)
                    after.append(min(1, max(0, sum(parts))))
                state = after
            total = (total + i * seed) % MODULUS
            assert (state[0] + BASE * state[1]) * UNIT == total, (seed, i)
    print("equal after every turn, and no sum passes 2048 units in any order")


if __name__ == "__main__":
    folder, turns, height, width = sys.argv[1], *map(int, sys.argv[2:5])
    activation = sys.argv[5] if len(sys.argv) > 5 else "clip"
    check([1, 2, 1023, 1024, 65537, 99999, 100000])
    model = Model()
    x = model.input("before", [1, len(STATE), height, width])
    for turn in range(turns):
        for n, (_, _, (weights, bias)) in enumerate(layers()):
            x = model.conv(x, weights, bias)
            name = "after" if turn == turns - 1 and n == 2 else None
            if activation == "clip":
                x = model.add("clip", model.shapes[x], x=x, alpha=model.half(0.0), beta=model.half(1.0), name=name)
            else:
                x = model.add("sigmoid_hard", model.shapes[x], x=x, alpha=model.half(1.0), beta=model.half(0.0), name=name)
    model.outputs.append(x)
    model.compile(folder)
    print(turns, "turns", model.count)
