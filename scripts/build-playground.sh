#!/bin/sh
set -e
cd "$(dirname "$0")/.."

cargo rustc --quiet --lib --release --target wasm32-unknown-unknown --crate-type cdylib
cp target/wasm32-unknown-unknown/release/khipu.wasm playground/khipu.wasm

python3 - <<'PY'
import json
from pathlib import Path

welcome = """// A function says what it needs and what it promises.
// Press Run, then change 30 to 300 and run it again.

fn withdraw(balance: number, amount: number) -> number
    requires amount > 0 && amount <= balance
    ensures result >= 0
{
    return balance - amount
}

print("left:", withdraw(100, 30))
"""
order = ["contracts", "shapes", "types", "fizzbuzz", "primes", "functions", "lists", "records", "strings", "none", "testing"]
examples = [{"name": "welcome", "source": welcome}] + [
    {"name": name, "source": Path(f"examples/{name}.kp").read_text()}
    for name in order
    if Path(f"examples/{name}.kp").exists()
]
Path("playground/examples.json").write_text(json.dumps(examples, indent=1) + "\n")
PY

echo "Built playground/. Serve it with: python3 -m http.server -d playground 8000"
