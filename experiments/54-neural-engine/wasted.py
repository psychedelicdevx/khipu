import random

TASKS = 100000


def collatz(n):
    turns = 0
    while n != 1:
        n = n // 2 if n % 2 == 0 else 3 * n + 1
        turns += 1
    return turns


def divisions(n):
    d = 2
    while d * d <= n:
        if n % d == 0:
            return d - 1
        d += 1
    return d - 2


def report(name, turns):
    print(f"{name}: {sum(turns) / len(turns):.1f} turns at the mean, {max(turns)} at most")
    for tile in (TASKS, 20000):
        for step in (max(turns), 100, 10):
            for order in ("as spawned", "sorted"):
                lengths = sorted(turns) if order == "sorted" else turns
                spent = 0
                for first in range(0, TASKS, tile):
                    part = lengths[first:first + tile]
                    spent += -(-max(part) // step) * step * len(part)
                print(f"  tiles of {tile}, stop after every {step} turns, {order}: {100 * (1 - sum(turns) / spent):.0f}% of the turns wasted")
            if step == max(turns):
                continue
            packed = sum(-(-one // step) * step for one in turns)
            print(f"  packed together after every {step} turns: {100 * (1 - sum(turns) / packed):.0f}% wasted")


report("collatz, 1 to 100,000", [collatz(n) for n in range(1, TASKS + 1)])
report("is_prime, 1 to 100,000", [divisions(n) for n in range(1, TASKS + 1)])
random.seed(54)
report("any length from 0 to 1,000", [random.randrange(1001) for _ in range(TASKS)])
