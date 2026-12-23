import importlib.util, os, re, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("check", ROOT / "scripts/check-docs.py")
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)
OUTSIDE = re.compile(r"Http\.(serve|get|post|request|connect|stream)|WebSocket|Postgres|Redis|Database|input\(|^import ", re.M)

binary, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
ran = tested = skipped = 0
with tempfile.TemporaryDirectory() as temp:
    for page in [ROOT / "README.md", *sorted(p for folder in ("docs", "book", "reference", "reference/stdlib", "internals") for p in (ROOT / folder).glob("*.md"))]:
        for line, body, _, after in check.snippets(page):
            if OUTSIDE.search(body) or after and after[0] == "error":
                skipped += 1
                continue
            name = f"{page.parent.name}-{page.stem}-{line}"
            (Path(temp) / f"{name}.kp").write_text(body)
            kinds = [("docs", [])] + [("doctest", ["test"])] * bool(re.search(r'^\s*(test "|example )', body, re.M))
            for group, words in kinds:
                probe = {**os.environ, "KHIPU_PROBE": str(out / f"{group}-{name}.jsonl")}
                subprocess.run([binary, *words, f"{name}.kp"], cwd=temp, env=probe, capture_output=True, stdin=subprocess.DEVNULL, timeout=60)
            ran, tested = ran + 1, tested + len(kinds) - 1
print(f"{ran} snippets ran, {tested} of them also tested, {skipped} skipped")
