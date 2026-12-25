use crate::lexer::{Span, scan_all};

pub const BUILTINS: &[(&str, &str)] = &[
    ("print", "fn print(values: any...)"),
    (
        "len",
        "fn len(value: string | list | map | set | record | bytes) -> number",
    ),
    ("push", "fn push(list: list<T>, item: T)"),
    (
        "range",
        "fn range(end: number) -> list<number>\nfn range(start: number, end: number) -> list<number>",
    ),
    ("keys", "fn keys(value: record) -> list<string>"),
    (
        "assert",
        "fn assert(condition: bool)\nfn assert(condition: bool, message: string)",
    ),
    ("assert_eq", "fn assert_eq(actual: any, expected: any)"),
    ("spawn", "fn spawn(function: fn, args: any...)"),
    ("channel", "fn channel() -> channel"),
    ("send", "fn send(channel: channel, value: any) -> bool"),
    ("receive", "fn receive(channel: channel) -> any"),
    (
        "close",
        "fn close(channel: channel)\nfn close(socket: channel, code: number, reason: string)",
    ),
];

pub struct Item {
    pub name: String,
    pub text: String,
}

fn without_long_parts(source: &str) -> String {
    let mut chars: Vec<char> = source.chars().collect();
    if let Ok((_, spans, comments)) = scan_all(source) {
        let mut long: Vec<Span> = spans.into_iter().chain(comments).collect();
        long.retain(|&(start, end)| end - start > 1 && chars[start..end].contains(&'\n'));
        long.sort_unstable();
        for (start, end) in long.into_iter().rev() {
            chars.drain(start..end);
        }
    }
    chars.into_iter().collect()
}

#[must_use]
pub fn outline(source: &str) -> Vec<Item> {
    let source = without_long_parts(source);
    let lines: Vec<&str> = source.lines().collect();
    let mut items = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        if line.starts_with("fn ") {
            let (header, next) = header(&lines, at, "");
            if !line.contains("#(") {
                items.push(Item {
                    name: declared(&header[0]),
                    text: header.join("\n"),
                });
            }
            at = next;
        } else if (line.starts_with("struct ") || line.starts_with("enum ")) && line.ends_with('{')
        {
            let mut text = vec![line.to_string()];
            at += 1;
            while at < lines.len() && lines[at] != "}" {
                let inner = lines[at];
                if inner.starts_with("    fn ") {
                    let (header, next) = header(&lines, at, "    ");
                    text.extend(header);
                    at = next;
                } else {
                    if !inner.trim().is_empty() {
                        text.push(inner.to_string());
                    }
                    at += 1;
                }
            }
            text.push("}".to_string());
            items.push(Item {
                name: declared(line),
                text: text.join("\n"),
            });
            at += 1;
        } else if ["struct ", "enum ", "type "]
            .iter()
            .any(|word| line.starts_with(word))
        {
            items.push(Item {
                name: declared(line),
                text: line.to_string(),
            });
            at += 1;
        } else {
            at += 1;
        }
    }
    items
}

fn header(lines: &[&str], start: usize, indent: &str) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut at = start;
    let clause = format!("{indent}    ");
    let unwritten = !lines[start].ends_with(['{', '}'])
        && lines[start + 1..]
            .iter()
            .find(|line| {
                let text = line.trim_start();
                !(text.is_empty() || text.starts_with("//") || line.starts_with(&clause))
            })
            .is_none_or(|line| *line != format!("{indent}{{"));
    if unwritten {
        out.push(lines[start].to_string());
        out.extend(
            lines[start + 1..]
                .iter()
                .take_while(|line| line.starts_with(&clause))
                .map(ToString::to_string),
        );
        let next = start + out.len();
        return (methods_dotted(out), next);
    }
    while at < lines.len() {
        let line = lines[at];
        let first = at == start;
        at += 1;
        if line == format!("{indent}{{") {
            break;
        }
        if let Some(open) = line.strip_suffix(" {").filter(|_| first) {
            out.push(open.to_string());
            break;
        }
        if first
            && line.ends_with('}')
            && let Some((open, _)) = line.split_once(" {")
        {
            out.push(open.to_string());
            return (methods_dotted(out), at);
        }
        out.push(line.to_string());
    }
    let close = format!("{indent}}}");
    while at < lines.len() && lines[at] != close {
        at += 1;
    }
    (methods_dotted(out), at + 1)
}

fn methods_dotted(mut header: Vec<String>) -> Vec<String> {
    if let Some(first) = header.first_mut()
        && let Some(paren) = first.find('(')
    {
        *first = format!("{}{}", first[..paren].replace('#', "."), &first[paren..]);
    }
    header
}

fn declared(line: &str) -> String {
    let words = line
        .trim_start()
        .split_once(' ')
        .map_or("", |(_, rest)| rest);
    let end = words
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(words.len());
    words[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_signatures_and_clauses_and_drops_bodies() {
        let source = "fn string#len(self: string) -> number\n    example \"abc\".len() == 3\n{\n    return len(self)\n}\n\nlet hidden = 1\n\nstruct Json {\n    depth: number,\n\n    fn parse(text: string) -> any\n        requires text != \"\"\n    {\n        return json_parse#(text)\n    }\n\n    fn empty() -> any {\n        return {}\n    }\n}\n\nfn add(a: number, b: number) -> number {\n    return a + b\n}\n\nenum Shade { Light, Dark }\n";
        let items = outline(source);
        let shown: Vec<(&str, &str)> = items
            .iter()
            .map(|item| (item.name.as_str(), item.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                (
                    "string",
                    "fn string.len(self: string) -> number\n    example \"abc\".len() == 3"
                ),
                (
                    "Json",
                    "struct Json {\n    depth: number,\n    fn parse(text: string) -> any\n        requires text != \"\"\n    fn empty() -> any\n}"
                ),
                ("add", "fn add(a: number, b: number) -> number"),
                ("Shade", "enum Shade { Light, Dark }"),
            ]
        );
    }

    #[test]
    fn code_inside_text_and_comments_is_not_declared() {
        let source = "/*\nfn no() {\n}\n*/\nlet s = \"\"\"\nfn no() {\n}\n\"\"\"\nfn yes() {\n}\n";
        let shown: Vec<String> = outline(source).into_iter().map(|item| item.text).collect();
        assert_eq!(shown, ["fn yes()"]);
    }

    #[test]
    fn a_function_on_one_line_ends_there() {
        let source = "fn a(n: number) -> number { return n * 2 }\nstruct P {\n    fn b(self) -> number { return 1 }\n    fn c(self) {}\n}\nfn d(n: number) -> number {\n    return n\n}\n";
        let shown: Vec<String> = outline(source).into_iter().map(|item| item.text).collect();
        assert_eq!(
            shown,
            [
                "fn a(n: number) -> number",
                "struct P {\n    fn b(self) -> number\n    fn c(self)\n}",
                "fn d(n: number) -> number",
            ]
        );
    }

    #[test]
    fn a_function_without_a_body_ends_with_its_clauses() {
        let source = "fn half(n: number) -> number\n    requires n > 0\n    costs 1\n    example half(4) == 2\n\n// next\nfn one() -> number {\n    return 1\n}\n\nstruct P {\n    fn a(self) -> number\n        ensures result > 0\n    fn b(self) -> number\n        requires true\n    {\n        return 1\n    }\n    fn c(self)\n        requires true\n}\n\nfn last(n: number)\n    requires n > 0\n";
        let items = outline(source);
        let shown: Vec<&str> = items.iter().map(|item| item.text.as_str()).collect();
        assert_eq!(
            shown,
            [
                "fn half(n: number) -> number\n    requires n > 0\n    costs 1\n    example half(4) == 2",
                "fn one() -> number",
                "struct P {\n    fn a(self) -> number\n        ensures result > 0\n    fn b(self) -> number\n        requires true\n    fn c(self)\n        requires true\n}",
                "fn last(n: number)\n    requires n > 0",
            ]
        );
    }

    #[test]
    fn the_whole_prelude_outlines_with_every_function_kept() {
        let items = outline(crate::stdlib::PRELUDE);
        let functions = crate::stdlib::PRELUDE
            .lines()
            .filter(|line| line.trim_start().starts_with("fn ") && !line.contains("#("))
            .count();
        let kept: usize = items
            .iter()
            .map(|item| {
                item.text
                    .lines()
                    .filter(|line| line.trim_start().starts_with("fn "))
                    .count()
            })
            .sum();
        assert_eq!(kept, functions);
        assert!(
            items
                .iter()
                .flat_map(|item| item.text.lines())
                .all(|line| !line.trim_start().starts_with("return "))
        );
        assert!(items.iter().any(|item| item.name == "Http"));
    }

    #[test]
    fn every_builtin_is_listed_once() {
        let natives: Vec<&str> = crate::value::NATIVES
            .iter()
            .map(|native| native.name)
            .filter(|name| !name.ends_with('#'))
            .collect();
        let listed: Vec<&str> = BUILTINS.iter().map(|&(name, _)| name).collect();
        assert_eq!(listed, natives);
    }
}
