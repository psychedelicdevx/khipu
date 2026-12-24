import collections, json, sys

PURPOSES = [
    ("the log", ("khipu::log::",)),
    ("sessions and tokens", ("khipu::jwt::", "khipu::auth::", "khipu::session::", "khipu::cookie::")),
    ("Redis client", ("khipu::redis::", "khipu::db::redis_run")),
    ("SQLite", ("khipu::sqlite::",)),
    ("Postgres client", ("khipu::postgres::", "khipu::db::")),
    ("JSON", ("khipu::http::json_stringify", "khipu::http::to_json", "khipu::http::from_json")),
    ("metrics", ("khipu::metrics::",)),
    ("copying between tasks", ("khipu::task::",)),
    ("bytecode and its values", ("khipu::vm::",)),
    ("reading and writing HTTP", ("khipu::http::",)),
]
KINDS = ["system calls", "allocation", "own code"]


def kind(leaf):
    if leaf.startswith("libsystem_kernel"):
        return KINDS[0]
    if "malloc" in leaf or leaf.endswith("free") or "deduplicated_symbol" in leaf and "malloc" in leaf:
        return KINDS[1]
    return KINDS[2]


def purpose(stack):
    for name, marks in PURPOSES:
        if any(mark in frame for frame in stack for mark in marks):
            return name
    return "the rest"


def within(stacks, *marks):
    return sum(number for number, stack in stacks if all(any(mark in frame for frame in stack) for mark in marks))


for path in sys.argv[1:]:
    stacks = json.load(open(path))
    whole = sum(number for number, _ in stacks)
    table = collections.Counter()
    calls = collections.Counter()
    for number, stack in stacks:
        table[purpose(stack), kind(stack[0])] += number
        if kind(stack[0]) == KINDS[0]:
            calls[purpose(stack), stack[0].split("!")[1]] += number
    share = lambda number: f"{100 * number / whole:5.1f}%"
    print(f"\n{path.split('/')[-1]}: {whole} samples\n{'':26}" + "".join(f"{one:>14}" for one in [*KINDS, "together"]))
    for name in [*(name for name, _ in PURPOSES), "the rest"]:
        row = [table[name, one] for one in KINDS]
        print(f"{name:26}" + "".join(f"{share(number):>14}" for number in [*row, sum(row)]))
    print(f"{'together':26}" + "".join(f"{share(sum(table[name, one] for name in {n for n, _ in table})):>14}" for one in KINDS))
    print("  " + ", ".join(f"{name} {call} {share(number).strip()}" for (name, call), number in calls.most_common(12)))
    text = within(stacks, "khipu::http::json_stringify", "Display::fmt")
    everything = within(stacks, "khipu::http::json_stringify")
    print(f"  json_stringify {share(everything)}, of it writing the text {share(text)}, making and dropping the tree {share(everything - text)}")
    print(f"  Postgres rows to records {share(within(stacks, 'khipu::db::', 'Outc::rows'))}, receiving {share(within(stacks, 'khipu::postgres', '10Con::receive'))}")
