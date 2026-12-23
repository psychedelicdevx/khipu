import json
import statistics
import sys

for path in sys.argv[1:]:
    rows = [json.loads(line) for line in open(path)]
    started = [row for row in rows if row["failing"]]
    first = [row for row in rows if row.get("right_at") == 1]
    print(f"{path}: {len(rows)} breakages")
    print(f"  fail something: {len(started)}")
    print(f"  some edit passes: {sum(1 for row in started if row['shown'])}")
    print(f"  right first: {len(first)}")
    print(f"  right in the first three: {sum(1 for row in rows if row.get('right_at', 99) <= 3)}")
    print(f"  right among those that passed: {sum(1 for row in rows if 'right' in row)}")
    print(f"  pairs not finished in time: {sum(1 for row in started if row['pairs_left'])}")
    for key in ("first_ms", "total_ms", "tried", "passed"):
        values = [row[key] for row in started if key in row]
        print(f"  {key}: median {statistics.median(values):.0f}, most {max(values)}")
    for row in started:
        shown = row["shown"]
        asking = row.get("asking")
        note = f"answers {asking['answers']}" if asking else ""
        wrong = shown[0].get("wrong", "") if shown else ""
        edits = shown[0]["edits"] if shown else "-"
        print(f"  {row['name']:20} at {row.get('right_at', '-')!s:3} passed {row['passed']:5} tried {row['tried']:6} "
              f"first {row.get('first_ms', '-')!s:5} ms  {edits:30} {note}")
        if wrong:
            print("      " + " ".join(shown[0]["body"].split()) + "\n      " + wrong)
