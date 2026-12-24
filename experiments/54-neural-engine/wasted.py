import random

TASKS = 100000
TILE = 20000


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


def waste(turns, spent):
    return f"{100 * (1 - sum(turns) / spent):.0f}%"


def report(name, turns):
    print(f"{name}: {sum(turns) / len(turns):.1f} turns at the mean, {max(turns)} at most")
    for step in (100, 10):
        rounded = [-(-one // step) * step for one in turns]
        tiles = lambda lengths: sum(max(lengths[first:first + TILE]) * TILE for first in range(0, TASKS, TILE))
        print(f"  a look every {step} turns: {waste(turns, tiles(rounded))} of the turns wasted as spawned, "
              f"{waste(turns, tiles(sorted(rounded)))} sorted by length, {waste(turns, sum(rounded))} packed again after every look")


report("collatz, 1 to 100,000", [collatz(n) for n in range(1, TASKS + 1)])
report("is_prime, 1 to 100,000", [divisions(n) for n in range(1, TASKS + 1)])
random.seed(54)
report("any length from 0 to 1,000", [random.randrange(1001) for _ in range(TASKS)])
