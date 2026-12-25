import os
import re
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KHIPU = ROOT / "target" / "release" / "khipu"
README = ROOT / "README.md"
TIMEOUT = 20
SERVES = re.compile(r"Http\.serve(_with)?\(|Net\.listen\(\d+\)\.serve\(")


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def snippets(path=README):
    text = path.read_text()
    found = []
    for match in re.finditer(r"^```([^\n]*)\n(.*?)^```", text, flags=re.M | re.S):
        info, body = match.group(1).split(), match.group(2)
        lang, name = (info + [""])[0], (info + ["", ""])[1]
        line = text[: match.start()].count("\n") + 2
        runnable = lang == "js" or (path.parent.name not in ("book", "reference", "stdlib", "internals") and lang == "" and re.match(r"^(fn|let|struct|enum) ", body))
        if runnable:
            after = re.match(r"\s*```(output|error)\n(.*?)^```", text[match.end() :], flags=re.M | re.S)
            found.append((line, body, name, after.groups() if after else None))
    return found


def orphans(path):
    text = path.read_text()
    found = []
    previous = None
    for match in re.finditer(r"^```([^\n]*)\n(.*?)^```", text, flags=re.M | re.S):
        lang = (match.group(1).split() + [""])[0]
        if lang in ("output", "error"):
            follows_js = previous and previous[0] == "js" and not text[previous[1] : match.start()].strip()
            if not follows_js:
                found.append(text[: match.start()].count("\n") + 1)
        previous = (lang, match.end())
    return found


def excerpts(path):
    text = path.read_text()
    found = []
    for match in re.finditer(r"^```excerpt ([^\n]+)\n(.*?)^```", text, flags=re.M | re.S):
        line = text[: match.start()].count("\n") + 2
        found.append((line, match.group(2), match.group(1)))
    return found


def signatures(text):
    found = []
    struct = None
    for line in text.splitlines():
        if line.startswith("struct "):
            struct = line.split()[1]
        elif line == "}":
            struct = None
        elif line.startswith("    fn ") and struct:
            found.append(f"fn {struct}.{line.strip()[3:]}")
        elif line.startswith("fn "):
            found.append(line)
    return found


def run(args, cwd, stdin_text="", timeout=TIMEOUT):
    return subprocess.run(
        [str(KHIPU), *args],
        cwd=cwd,
        input=stdin_text,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def wait_for_server(process, port):
    deadline = time.time() + 10
    while time.time() < deadline:
        if process.poll() is not None:
            return False
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                return True
        except OSError:
            time.sleep(0.05)
    return False


class Checker:
    def __init__(self):
        self.failures = []
        self.checked = 0
        self.skipped = []
        self.servers = []
        self.port = free_port()

    def fail(self, what, detail):
        self.failures.append(f"{what}\n{detail.rstrip()}")

    def ok(self, what):
        self.checked += 1
        print(f"  ok  {what}")

    def program(self, what, source, cwd, expected=None):
        if SERVES.search(source) and self.servers:
            self.port = free_port()
        source = source.replace("8080", str(self.port))
        path = Path(cwd) / "main.kp"
        path.write_text(source)
        if SERVES.search(source) and not (expected and expected[0] == "error"):
            process = subprocess.Popen(
                [str(KHIPU), path.name], cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
            )
            self.servers.append(process)
            if wait_for_server(process, self.port):
                return self.ok(f"{what} (serving)")
            _, errors = process.communicate(timeout=5)
            return self.fail(what, errors or "the server did not start")
        if 'test "' in source or re.search(r"^\s*example ", source, re.M):
            result = run(["test", path.name], cwd)
        else:
            result = run([path.name], cwd)
        if expected:
            kind, text = expected
            shown = result.stderr if kind == "error" else result.stdout
            if (result.returncode != 0) != (kind == "error"):
                return self.fail(what, f"expected it to {'fail' if kind == 'error' else 'succeed'}\n{result.stderr}")
            if shown.rstrip("\n") != text.rstrip("\n"):
                return self.fail(what, f"expected this {kind}:\n{text}\nbut got:\n{shown}")
            return self.ok(what)
        if result.returncode != 0:
            return self.fail(what, result.stderr or result.stdout)
        self.ok(what)

    def docs(self, files):
        for path in files:
            with tempfile.TemporaryDirectory() as temp:
                project = Path(temp) / "project"
                colors = Path(temp) / "colors"
                project.mkdir()
                colors.mkdir()
                (colors / "main.kp").write_text(
                    'fn red(text: string) -> string {\n    return "<red>${text}</red>"\n}\n'
                )
                (project / "khipu.json").write_text('{ "name": "project", "dependencies": { "colors": "path:../colors" } }\n')
                install = run(["install"], project)
                if install.returncode != 0:
                    self.fail(f"{path.name}: installing the colors package for the import snippet", install.stderr)
                for line, body, name, expected in snippets(path):
                    if name:
                        (project / name).write_text(body)
                    self.program(f"{path.relative_to(ROOT)} snippet at line {line}", body, project, expected)
                self.stop_servers()
                for line in orphans(path):
                    self.fail(f"{path.relative_to(ROOT)} block at line {line}", "an output or error block must follow a js block directly")
                for line, body, source in excerpts(path):
                    what = f"{path.relative_to(ROOT)} excerpt of {source} at line {line}"
                    if body in (ROOT / source).read_text():
                        self.ok(what)
                    else:
                        self.fail(what, "the excerpt is not in the file as written")

    def readme(self):
        self.docs([README, *sorted(ROOT.glob("docs/*.md"))])

    def book(self):
        self.docs(sorted(ROOT.glob("book/*.md")))

    def reference(self):
        self.docs(sorted(ROOT.glob("reference/*.md")))
        self.docs(sorted(ROOT.glob("reference/stdlib/*.md")))
        self.library()

    def library(self):
        listed = signatures(run(["api"], ROOT).stdout)
        pages = [path for path in ROOT.glob("reference/stdlib/*.md") if path.name != "README.md"]
        shown = [line for path in pages for line in signatures("".join(re.findall(r"^```text\n(.*?)^```", path.read_text(), flags=re.M | re.S)))]
        for line in sorted(set(listed) - set(shown)):
            self.fail("reference/stdlib", f"no page has: {line}")
        for line in sorted(set(shown) - set(listed)):
            self.fail("reference/stdlib", f"khipu api does not print: {line}")
        if set(shown) == set(listed):
            self.ok(f"reference/stdlib has all {len(set(listed))} signatures of khipu api")

    def internals(self):
        self.docs(sorted(ROOT.glob("internals/*.md")))

    def examples(self):
        for path in sorted(ROOT.glob("examples/**/*.kp")):
            if path.parent.name == "modules" and path.name != "main.kp":
                continue
            source = path.read_text()
            if "programs" in path.parts and not SERVES.search(source):
                continue
            needed = re.findall(r'Process\.env\("(KHIPU_[A-Z_]+)"\)', source)
            missing = [name for name in needed if name not in os.environ]
            if missing:
                self.skipped.append(f"{path.relative_to(ROOT)} (set {' and '.join(missing)} to run it)")
                print(f"  skip {self.skipped[-1]}")
                continue
            with tempfile.TemporaryDirectory() as temp:
                (Path(temp) / "examples").symlink_to(ROOT / "examples")
                for sibling in path.parent.glob("*.kp"):
                    (Path(temp) / sibling.name).write_text(sibling.read_text().replace("8080", str(self.port)))
                if "Http.get(" in source or "Http.post(" in source:
                    server = path.parent / "server.kp"
                    if server.exists():
                        self.program(f"{server.relative_to(ROOT)}", server.read_text(), temp)
                self.program(str(path.relative_to(ROOT)), source, temp)
                self.stop_servers()

    def stop_servers(self):
        for process in self.servers:
            process.kill()
            process.wait()
        self.servers.clear()
        self.port = free_port()


def main():
    if not KHIPU.exists():
        print("build the release binary first: cargo build --release", file=sys.stderr)
        return 2
    checker = Checker()
    checker.readme()
    checker.book()
    checker.reference()
    checker.internals()
    checker.examples()
    print(f"\n{checker.checked} snippets and examples ran, {len(checker.skipped)} skipped")
    for skipped in checker.skipped:
        print(f"  skipped {skipped}")
    if checker.failures:
        print(f"{len(checker.failures)} failed:\n", file=sys.stderr)
        for failure in checker.failures:
            print(failure + "\n", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
