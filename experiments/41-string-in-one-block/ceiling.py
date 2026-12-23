"""ceiling.py <counting binary> <program.kp>...

What the largest heap of each program would be with each string in one block, and with
the unused end of each list gone. The counting binary is described in the write-up.
A text without a block of counts beside it is no value yet, so the sums are scaled to the strings that have one."""

import json
import os
import subprocess
import sys

LADDER = list(range(16, 129, 16))
while LADDER[-1] < 32768:
    LADDER += [LADDER[-1] + step * LADDER[-1] // 4 for step in range(1, 5)]


def block(size):
    if size == 0:
        return 0
    return next((held for held in LADDER if held >= size), (size + 16383) // 16384 * 16384)


def main():
    print(f"{'program':12} {'heap KB':>8} {'strings':>8} {'text B':>7} {'in two':>7} {'inline':>7} {'in one':>7}   lists  room, all  room, small")
    for program in sys.argv[2:]:
        report = subprocess.run([sys.argv[1], program], capture_output=True, text=True, check=True).stderr
        found = json.loads(report.splitlines()[-1])
        texts = [(size, count) for size, count in found["texts"] if size < 4097]
        strings = sum(count for _, count in texts)
        before = sum(count * (48 + block(size)) for size, count in texts)
        inline = sum(count * (48 + (block(size) if size > 30 else 0)) for size, count in texts)
        after = sum(count * block(16 + size) for size, count in texts)
        middle, seen = 0, 0
        for size, count in texts:
            seen += count
            if seen * 2 >= strings:
                middle = size
                break
        heap = found["peak"]
        share = min(1, found["boxes"] / max(strings, 1))
        before, inline, after = before * share, inline * share, after * share
        lists, used, held, small, room, _ = found["lists"]
        print(
            f"{os.path.basename(program)[:-3]:12} {heap / 1024:8.0f} {found['boxes']:8} {middle:7} "
            f"{before / heap:7.1%} {(before - inline) / heap:7.1%} {(before - after) / heap:7.1%} "
            f"{lists:7} {room / heap:9.1%} {small / heap:9.1%}"
        )


main()
