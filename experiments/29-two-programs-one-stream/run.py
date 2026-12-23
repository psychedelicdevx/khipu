import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
RUNS, COUNT = 7, 2000


def once(binary, path, way, rounds):
    ran = subprocess.run(
        ["/usr/bin/time", "-l", binary, path, way, str(rounds), str(COUNT)], capture_output=True, text=True, check=True
    )
    seconds = float(re.search(r"([\d.]+) user", ran.stderr)[1])
    instructions = int(re.search(r"(\d+)\s+instructions retired", ran.stderr)[1])
    cycles = int(re.search(r"(\d+)\s+cycles elapsed", ran.stderr)[1])
    return (seconds * 1000, instructions / rounds / COUNT, cycles / rounds / COUNT), ran.stdout


def on_bytecode(path, folder):
    text = re.sub(r"^( *)((?:for|while) .*\{)$", r'\1\2\n\1    if false { print("") }', path.read_text(), flags=re.M)
    slow = Path(folder) / path.name
    slow.write_text(text)
    return slow


def median(samples, field):
    values = sorted(sample[field] for sample in samples)
    return values[len(values) // 2], values[0], values[-1]


for path in sorted(HERE.glob("*.kp")):
    with tempfile.TemporaryDirectory() as folder:
        slow = on_bytecode(path, folder)
        small = {once(sys.argv[1], file, way, 50)[1] for file in (path, slow) for way in ("apart", "woven")}
    assert len(small) == 1, (path, small)
    rounds = 5000 if path.stem == "crunch_crunch" else 150000
    samples = {(binary, way): [] for binary in sys.argv[1:] for way in ("apart", "woven")}
    outputs = set()
    for _ in range(RUNS):
        for (binary, way), took in samples.items():
            sample, output = once(binary, path, way, rounds)
            took.append(sample)
            outputs.add(output)
    assert len(outputs) == 1, (path, outputs)
    for binary in sys.argv[1:]:
        cells = []
        for way in ("apart", "woven"):
            took = samples[binary, way]
            ms, instructions, cycles = (median(took, field) for field in range(3))
            cells.append(f"{way} {ms[0]:.0f} ms ({ms[1]:.0f}-{ms[2]:.0f}) {instructions[0]:5.1f} instructions {cycles[0]:5.2f} cycles ({cycles[1]:.2f}-{cycles[2]:.2f})")
        gain = median(samples[binary, "apart"], 2)[0] / median(samples[binary, "woven"], 2)[0]
        print(f"{path.stem:14} {Path(binary).name:12} {'  '.join(cells)}  gain {gain:.2f}x", flush=True)
