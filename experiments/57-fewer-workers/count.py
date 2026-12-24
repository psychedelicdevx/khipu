import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parents[1] / "31-weave-copies"))
from spent import median, run

khipu, runs, programs = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
samples = {program: [] for program in programs}
for _ in range(runs):
    for program in programs:
        samples[program].append(run([khipu, program])[0])
for program in programs:
    cells = [f"{field} {median(samples[program], field)[0]:.1f} ({median(samples[program], field)[1]:.1f}-{median(samples[program], field)[2]:.1f})"
             for field in ("ms", "cpu", "instructions", "cycles", "mj")]
    print(f"{Path(program).name:12}", " | ".join(cells), flush=True)
