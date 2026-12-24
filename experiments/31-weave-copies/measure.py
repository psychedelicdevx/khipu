import sys
from pathlib import Path

from spent import median, run

before, after, runs = sys.argv[1], sys.argv[2], int(sys.argv[3])
for argument in sys.argv[4:]:
    path, _, change = argument.partition(":")
    command, copy = [path], None
    if change:
        name, value = change.split("=")
        text = Path(path).read_text()
        line = next(line for line in text.splitlines() if line.startswith(f"let {name} = "))
        copy = Path(path).with_suffix(f".{value}.kp")
        copy.write_text(text.replace(line, f"let {name} = {value}", 1))
        command = [copy]
    samples, outputs = {before: [], after: []}, set()
    for turn in range(runs + 1):
        for binary in (before, after) if turn % 2 else (after, before):
            sample, output = run([binary, *command])
            outputs.add(output)
            if turn:
                samples[binary].append(sample)
    if copy:
        copy.unlink()
    label = Path(path).stem + (f" {change}" if change else "")
    cells = []
    for field, unit in (("ms", "ms"), ("cpu", "ms"), ("mj", "mJ")):
        old, new = (median(samples[binary], field) for binary in (before, after))
        cells.append(
            f"{field} {old[0]:.1f} ({old[1]:.1f}-{old[2]:.1f}) -> {new[0]:.1f} ({new[1]:.1f}-{new[2]:.1f}) {unit} {old[0] / new[0]:.2f}x"
        )
    same = "outputs equal" if len(outputs) == 1 else f"OUTPUTS DIFFER {outputs}"
    print(f"{label:24} " + " | ".join(cells) + f" | {same}", flush=True)
