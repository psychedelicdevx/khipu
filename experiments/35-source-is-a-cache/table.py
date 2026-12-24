import json
import statistics
import sys

for path in sys.argv[1:]:
    rows = [json.loads(line) for line in open(path)]
    told = [row for row in rows if "stuck" not in row]
    right = [row for row in told if row.get("right")]
    wrong = [row for row in told if row.get("right") is False]
    nothing = [row for row in told if not row["body"]]
    print(f"{path}: {len(told)} searches, {len(right)} right, {len(wrong)} wrong, {len(nothing)} nothing found")
    for label, group in (("right", right), ("wrong", wrong), ("nothing", nothing)):
        if group:
            tried = [row["tried"] for row in group]
            times = [row["ms"] for row in group]
            print(f"  {label}: tried {statistics.median(tried):,.0f} ({min(tried):,}-{max(tried):,}), "
                  f"ms {statistics.median(times):,.0f} ({min(times):,}-{max(times):,})")
    for row in rows:
        if "stuck" in row:
            print(f"  {row['name']:18} +{row['more']} {row['stuck']}")
            continue
        mark = "right" if row.get("right") else "WRONG" if row["body"] else "-"
        more = f" +{row['more']}" if "more" in row else ""
        body = " ".join((row["body"] or "").split())
        print(f"  {row['name']:18}{more} {mark:6}{row['shape']:11}{row['points']:3} points {row['tried']:12,} tried {row['ms']:6} ms  {body}")
        if row.get("asked"):
            print(f"      told {row['asked']}")
        if row.get("wrong"):
            print(f"      {row['wrong']}")
