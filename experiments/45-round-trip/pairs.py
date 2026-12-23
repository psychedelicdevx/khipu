import re
from pathlib import Path

HERE = Path(__file__).parent

PAIRS = {
    "json": ("write_json", "read_json"),
    "base64": ("write_base64", "read_base64"),
    "hex": ("write_hex", "read_hex"),
    "query": ("write_query", "read_query"),
    "url": ("write_url", "read_url"),
    "cookies": ("write_cookies", "read_cookies"),
    "date": ("write_date", "read_date"),
    "headers": ("write_headers", "read_headers"),
    "allow": ("write_allow", "read_allow"),
    "password": ("write_password_hash", "read_password_hash"),
    "set_cookie": ("write_set_cookie", "read_set_cookie"),
    "library_base64": ("write_base64", "base64_decode"),
    "library_query": ("write_query", "query_parse"),
    "library_cookies": ("write_cookies", "cookie_parse"),
}
KNOWN = list(PAIRS)[:8]
HELD_OUT = list(PAIRS)[8:]

CHANGED = """
fn changed(text: string, at: number, cut: bool, put: string) -> string {
    let start = at.abs().floor() % (text.len() + 1)
    let end = start
    if cut && start < text.len() {
        end = start + 1
    }
    return text.slice(0, start) + put + text.slice(end, text.len())
}
"""


def source(name):
    return (HERE / "pairs" / f"{name}.kp").read_text()


class Pair:
    def __init__(self, name):
        self.name = name
        self.write, self.read = PAIRS[name]
        self.source = source(name)
        head = re.search(
            rf"^fn {self.write}\((\w+): ([^\n]+?)\) -> string(?: \{{|\n((?:    requires [^\n]*\n)+)\{{)$",
            self.source, re.M,
        )
        self.param, self.type, clauses = head.groups()
        self.requires = [line.strip() for line in (clauses or "").split("\n") if line.strip()]

    def with_ensures(self, text):
        line = f"    ensures {self.read}(result) == {self.param}\n"
        lines = text.split("\n")
        at = next(i for i, l in enumerate(lines) if l.startswith(f"fn {self.write}("))
        if lines[at].endswith(" {"):
            lines[at] = lines[at][:-2] + "\n" + line + "{"
        else:
            while lines[at] != "{":
                at += 1
            lines[at] = line + "{"
        return "\n".join(lines)

    def clauses(self):
        return "".join(f"    {clause}\n" for clause in self.requires)

    def comes_back(self, salt=""):
        return (
            f"\nfn comes_back{salt}({self.param}: {self.type}) -> bool\n{self.clauses()}    ensures result\n{{\n"
            f"    return {self.read}({self.write}({self.param})) == {self.param}\n}}\n"
        )

    def after_a_change(self, strict, salt=""):
        text = f"changed({self.write}({self.param}), at, cut, put)"
        kept = f"{self.write}(back ?? {self.param}) == text" if strict else f"{self.read}({self.write}(back ?? {self.param})) == back"
        name = "one_spelling" if strict else "settles"
        return CHANGED + (
            f"\nfn {name}{salt}({self.param}: {self.type}, at: number, cut: bool, put: string) -> bool\n"
            f"{self.clauses()}    ensures result\n{{\n    let text = {text}\n    let back = {self.read}(text)\n"
            f"    return back == none || {kept}\n}}\n"
        )

    def program(self, form, strict, text=None, salt=""):
        text = self.source if text is None else text
        if form in ("ensures", "ensures+changed"):
            text = self.with_ensures(text)
            if salt:
                text = re.sub(rf"\b{self.write}\b", self.write + salt, text)
        else:
            text += self.comes_back(salt)
        if form.endswith("+changed"):
            more = self.after_a_change(strict, salt)
            if salt and form.startswith("ensures"):
                more = re.sub(rf"\b{self.write}\b", self.write + salt, more)
            text += more
        return text


TOKEN = re.compile(r'"(?:\\.|\$\{[^}]*\}|[^"\\])*"|\w+(?:\.\d+)?|[<>=!]=|->|=>|&&|\|\||\s+|.', re.S)
SWAPS = {"<": "<=", "<=": "<", ">": ">=", ">=": ">", "==": "!=", "!=": "==",
         "+": "-", "-": "+", "*": "/", "/": "*", "%": "*", "&&": "||", "||": "&&",
         "true": "false", "false": "true"}
STATEMENT = re.compile(r"(?!let )(?:return\b.*|break|continue|[\w.\[\]]+ = .*|[\w.]+\(.*\))$")


def shorter(text):
    inner = text[1:-1]
    if not inner:
        return '"x"'
    at = 0
    while inner.startswith("${", at):
        at = inner.index("}", at) + 1
    if at == len(inner):
        return None
    size = 2 if inner[at] == "\\" else 1
    return '"' + inner[:at] + inner[at + size:] + '"'


def every_fault(text):
    found, at, declares = [], 0, False
    for line in text.split("\n"):
        if re.match(r"(struct|enum) ", line):
            declares = True
        skipped = declares or line.strip().startswith("requires")
        if line == "}":
            declares = False
        if not skipped:
            here = at
            tokens = [m.group() for m in TOKEN.finditer(line)]
            for i, token in enumerate(tokens):
                spaced = 0 < i < len(tokens) - 1 and tokens[i - 1].isspace() and tokens[i + 1].isspace()
                new = None
                if token[0] == '"':
                    new = shorter(token)
                elif re.fullmatch(r"\d+(\.\d+)?", token):
                    new = str(int(token) + 1) if token.isdigit() else str(float(token) + 1)
                elif token in ("true", "false") or token in SWAPS and spaced:
                    new = SWAPS[token]
                elif token == "!":
                    new = ""
                if new is not None:
                    found.append((here, here + len(token), new))
                here += len(token)
            body = line.strip()
            if STATEMENT.match(body) and body.count("(") == body.count(")") and body.count("{") == body.count("}"):
                found.append((at, at + len(line), ""))
        at += len(line) + 1
    return found


def faults(text, most=60):
    every = every_fault(text)
    if len(every) > most:
        every = [every[i * len(every) // most] for i in range(most)]
    return [(text[:a].count("\n") + 1, text[a:b].strip(), new, text[:a] + new + text[b:]) for a, b, new in every]
