import html
import os
import posixpath
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from html.parser import HTMLParser
from pathlib import Path
from string import Template
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
README = ROOT / "README.md"
PLAYGROUND = ROOT / "playground"
ICON = ROOT / "editors" / "vscode" / "icons" / "khipu.svg"
REPOSITORY = "https://github.com/psychedelicdevx/khipu"
FOLDERS = ["book", "reference", "reference/stdlib", "internals", "docs"]
LISTED = re.compile(r"^(?:\d+\.|[-*|]) *\[[^\]]*\]\(([^)#]+\.md)\)", re.M)
FENCE = re.compile(r"^```([^\n]*)\n(.*?)^```", re.M | re.S)
EXTERNAL = re.compile(r"[a-z][a-z0-9+.-]*:|//", re.I)
CORDS = {"book": "Book", "reference": "Reference", "reference/stdlib": "Library", "internals": "Internals", "docs": "Guides"}
LANGUAGES = {".rs": "rust", ".kp": "khipu"}


def ordered(folder):
    index = folder / "README.md"
    source = index if index.exists() else README
    listed = [(source.parent / target).resolve() for target in LISTED.findall(source.read_text())]
    place = {path: number for number, path in reversed(list(enumerate(listed)))}
    return sorted(folder.glob("*.md"), key=lambda path: (path != index, place.get(path, len(listed)), path.name))


def output_path(source):
    path = source.relative_to(ROOT)
    return path.with_name("index.html" if path.name == "README.md" else f"{path.stem}.html").as_posix()


def home(text):
    def find(what, pattern):
        match = re.search(pattern, text, re.M | re.S)
        if not match:
            sys.exit(f"README.md no longer has {what}, which the home page is made from")
        return match.group()

    about = find("a paragraph starting 'In daily use'", r"^In daily use.*?\n\n")
    parts = [find(f"a section '{name}'", rf"^## {name}\n.*?(?=^## |\Z)") for name in ("Documentation", "A taste", "Getting started")]
    parts[0] = re.sub(r"^All of it is online.*\n\n", "", parts[0], flags=re.M)
    return f"# Khipu\n\n{about}" + "".join(parts)


def fence(match):
    lang, name = (match.group(1).split() + ["", ""])[:2]
    label = name or {"output": "Output", "error": "Error"}.get(lang, "")
    if lang == "js":
        lang = "khipu"
    elif lang == "excerpt":
        lang = LANGUAGES.get(Path(name).suffix, "text")
    shown = f'<p class="label">{html.escape(label)}</p>\n\n' if label else ""
    return f"{shown}```{lang}\n{match.group(2)}```"


def link(source, target, pages):
    if target.startswith("#") or EXTERNAL.match(target):
        return target
    path, hash_mark, anchor = target.partition("#")
    file = (source.parent / unquote(path)).resolve()
    if file in pages:
        return posixpath.relpath(pages[file], posixpath.dirname(pages[source]) or ".") + hash_mark + anchor
    if file.exists() and file.is_relative_to(ROOT):
        return f"{REPOSITORY}/{'tree' if file.is_dir() else 'blob'}/main/{file.relative_to(ROOT).as_posix()}{hash_mark}{anchor}"
    return target


def render(source, pages):
    text = source.read_text()
    text = FENCE.sub(fence, home(text) if source == README else text)
    body = subprocess.run(
        ["pandoc", "--from=gfm-tex_math_dollars", "--to=html5", "--wrap=none", f"--syntax-definition={SITE / 'khipu.xml'}"],
        input=text,
        stdout=subprocess.PIPE,
        encoding="utf-8",
        check=True,
    ).stdout
    body = re.sub(r'href="([^"]*)"', lambda match: f'href="{html.escape(link(source, html.unescape(match.group(1)), pages))}"', body)
    return body.replace("<table", '<div class="table"><table').replace("</table>", "</table></div>")


def heading(body, source):
    match = re.search(r"<h1[^>]*>(.*?)</h1>", body, re.S)
    if not match:
        sys.exit(f"{source.relative_to(ROOT)} has no top heading to take its title from")
    return re.sub(r"<[^>]+>", "", match.group(1))


def sidebar(current, sections, pages, titles):
    def item(path, text):
        mark = ' aria-current="page"' if path == current else ""
        return f'<li><a href="{link(current, os.path.relpath(path, current.parent), pages)}"{mark}>{text}</a></li>'

    playground = posixpath.relpath("playground/index.html", posixpath.dirname(pages[current]) or ".")
    shown = [f"<ul>{item(README, 'Home')}<li><a href=\"{playground}\">Playground</a></li></ul>"]
    for name, files in sections:
        opened = " open" if current in files else ""
        items = "\n".join(item(path, "Overview" if path.name == "README.md" else titles[path]) for path in files)
        shown.append(f"<details{opened}><summary>{name}</summary>\n<ul>\n{items}\n</ul></details>")
    return "\n".join(shown)


def contents(body):
    found = re.findall(r'<h2 id="([^"]*)"[^>]*>(.*?)</h2>', body, re.S)
    if len(found) < 2:
        return ""
    items = "\n".join(f'<li><a href="#{anchor}">{re.sub(r"</?a[^>]*>", "", text)}</a></li>' for anchor, text in found)
    return f'<nav class="contents" aria-labelledby="_contents">\n<p id="_contents">On this page</p>\n<ul>\n{items}\n</ul>\n</nav>'


def running_head(current, files, pages, titles):
    index = files[0]
    numbered = [path for path in files if path.name != "README.md"]
    if current not in numbered:
        return ""
    href = link(current, os.path.relpath(index, current.parent), pages)
    name = titles[index] if index.name == "README.md" else "Guides"
    return f'<p class="running"><a href="{href}">{name}</a> <span>{numbered.index(current) + 1} of {len(numbered)}</span></p>'


def khipu(groups, pages):
    cords = []
    for number, (folder, files) in enumerate(groups):
        count = sum(path.name != "README.md" for path in files)
        x, top, end = 50 + number * 100, 34 - 7 * (2 - abs(2 - number)), 262 + 14 * (number % 2)
        tens = "".join(f'<circle cx="{x}" cy="{top + 48 + 17 * knot}" r="7.5"/>' for knot in range(count // 10))
        turns = "".join(f'<ellipse cx="{x}" cy="{top + 122 + 9 * turn}" rx="8.5" ry="4" transform="rotate(-14 {x} {top + 122 + 9 * turn})"/>' for turn in range(count % 10))
        cords.append(
            f'<a href="{pages[files[0]]}" class="cord cord-{number + 1}" aria-label="{CORDS[folder]}, {count} pages">'
            f'<rect x="{x - 48}" y="{top}" width="96" height="{end - top + 40}"/>'
            f'<path d="M{x} {top} V{end}"/>{tens}{turns}<text x="{x}" y="{end + 26}">{CORDS[folder]}</text></a>'
        )
    return (
        '<figure class="cords"><svg viewBox="0 0 500 310" role="group" aria-label="The parts of this site">'
        '<path class="main-cord" d="M8 38 Q250 2 492 38"/>' + "".join(cords) + "</svg>\n"
        "<figcaption>Each cord is a part of this site. Its knots count the pages the way a khipu does: tens above, ones below.</figcaption></figure>"
    )


def opening(body, figure):
    match = re.match(r"\s*(<h1.*?</h1>\s*<p>.*?</p>)", body, re.S)
    if not match:
        sys.exit("the home page no longer starts with a heading and a paragraph")
    enter = '<p class="try"><a href="playground/index.html">Try it in your browser</a></p>'
    return f'<div class="opening"><div>{match.group(1)}\n{enter}</div>\n{figure}</div>{body[match.end():]}'


class Links(HTMLParser):
    def __init__(self, text):
        super().__init__()
        self.ids = set()
        self.links = []
        self.feed(text)

    def handle_starttag(self, tag, attrs):
        for name, value in attrs:
            if name == "id":
                self.ids.add(value)
            elif name in ("href", "src"):
                self.links.append(value or "")


def broken(written, files):
    parsed = {name: Links(text) for name, text in written.items()}
    found = []
    for name, page in parsed.items():
        for target in dict.fromkeys(page.links):
            if EXTERNAL.match(target):
                continue
            path, _, anchor = target.partition("#")
            file = posixpath.normpath(posixpath.join(posixpath.dirname(name), unquote(path))) if path else name
            if file not in parsed and file not in files:
                found.append(f"{name}: {target or 'an empty link'}: no such file")
            elif anchor and (file not in parsed or unquote(anchor) not in parsed[file].ids):
                found.append(f"{name}: {target}: no such anchor")
    return found


def main():
    if not shutil.which("pandoc"):
        print("install pandoc first: https://pandoc.org/installing.html", file=sys.stderr)
        return 2
    out = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target" / "site")
    groups = [(folder, ordered(ROOT / folder)) for folder in FOLDERS]
    order = [README, *(path for _, files in groups for path in files)]
    pages = {path: output_path(path) for path in order}
    with ThreadPoolExecutor(5) as pool:
        bodies = dict(zip(order, pool.map(lambda path: render(path, pages), order)))
    titles = {path: heading(body, path) for path, body in bodies.items()}
    sections = [(titles.get(ROOT / folder / "README.md", CORDS[folder]), files) for folder, files in groups if files]
    section_of = {path: name for name, files in sections for path in files}

    files_of = {path: files for _, files in groups for path in files}
    bodies[README] = opening(bodies[README], khipu(groups, pages))

    template = Template((SITE / "page.html").read_text())
    written = {}
    for number, path in enumerate(order):
        def step(other, rel, word):
            href = link(path, os.path.relpath(other, path.parent), pages)
            return f'<a rel="{rel}" href="{href}"><span>{word}</span> {titles[other]}</a>'

        names = dict.fromkeys([titles[path], section_of.get(path, "Khipu"), "Khipu"])
        written[pages[path]] = template.substitute(
            title=" · ".join(names),
            root="../" * pages[path].count("/"),
            sidebar=sidebar(path, sections, pages, titles),
            body=bodies[path],
            running=running_head(path, files_of[path], pages, titles) if path in files_of else "",
            contents=contents(bodies[path]) if path != README else "",
            previous=step(order[number - 1], "prev", "Previous") if number else "",
            next=step(order[number + 1], "next", "Next") if number + 1 < len(order) else "",
        )

    for name, text in written.items():
        file = out / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
    files = {"style.css": SITE / "style.css", "khipu.svg": ICON}
    files |= {f"playground/{name}": PLAYGROUND / name for name in ("index.html", "worker.js", "khipu.wasm", "examples.json")}
    (out / "playground").mkdir(exist_ok=True)
    for name, source in files.items():
        if source.exists():
            shutil.copyfile(source, out / name)
        else:
            print(f"{name} is missing, build it with scripts/build-playground.sh", file=sys.stderr)

    failures = broken(written, files)
    print(f"{len(written)} pages in {out}")
    if failures:
        print(f"{len(failures)} broken links:\n", file=sys.stderr)
        for failure in failures:
            print(failure, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
