use std::fmt::Write;

use crate::value::{Record, Value, equal};

const SHORT: usize = 60;
const AROUND: usize = 20;
const MOST_LINES: usize = 40;
const MOST_COMPARED: usize = 2_000;
const CONTEXT: usize = 2;

pub fn difference(actual: &Value, expected: &Value) -> String {
    let (got, wanted) = (format!("{actual:?}"), format!("{expected:?}"));
    let several = |value: &Value| matches!(value, Value::Str(text) if text.contains('\n'));
    if !several(actual)
        && !several(expected)
        && got.chars().count().max(wanted.chars().count()) <= SHORT
    {
        return format!("expected {}, got {}", plain(expected), plain(actual));
    }
    let mut parted = Parted::default();
    parted.compare(actual, expected, &mut String::new());
    let Some(first) = parted.first else {
        return format!("expected {}, got {}", clipped(&wanted), clipped(&got));
    };
    match parted.places {
        1 => first,
        2 => format!("{first}, and 1 more place"),
        places => format!("{first}, and {} more places", places - 1),
    }
}

fn plain(value: &Value) -> String {
    match value {
        Value::Str(text) => format!("\"{text}\""),
        other => other.to_string(),
    }
}

fn clipped(text: &str) -> String {
    if text.chars().count() <= SHORT {
        return text.to_string();
    }
    let kept: String = text.chars().take(SHORT - 3).collect();
    format!("{kept}...")
}

#[derive(Default)]
struct Parted {
    first: Option<String>,
    places: usize,
}

impl Parted {
    fn note(&mut self, path: &str, what: impl FnOnce() -> String) {
        self.places += 1;
        if self.first.is_none() {
            let place = match path {
                "" => String::new(),
                path => format!(" at {}", path.strip_prefix('.').unwrap_or(path)),
            };
            let what = what();
            let (line, rest) = what.split_once('\n').unwrap_or((&what, ""));
            let rest = if rest.is_empty() {
                String::new()
            } else {
                format!("\n{rest}")
            };
            self.first = Some(format!("{line}{place}{rest}"));
        }
    }

    fn compare(&mut self, actual: &Value, expected: &Value, path: &mut String) {
        if equal(actual, expected) == Some(true) {
            return;
        }
        match (actual, expected) {
            (Value::Str(got), Value::Str(wanted)) => self.note(path, || texts(got, wanted)),
            (Value::List(got), Value::List(wanted)) => {
                let (got, wanted) = (got.borrow().to_vec(), wanted.borrow().to_vec());
                self.items(&got, &wanted, path);
            }
            (Value::Record(got), Value::Record(wanted)) => {
                self.fields(&got.borrow(), &wanted.borrow(), path);
            }
            (Value::Instance(got), Value::Instance(wanted)) if got.def.name == wanted.def.name => {
                let (gots, wanteds) = (got.fields(), wanted.fields());
                for (name, (got, wanted)) in got.def.fields.iter().zip(gots.iter().zip(&*wanteds)) {
                    self.inside(got, wanted, path, |path| {
                        let _ = write!(path, ".{name}");
                    });
                }
            }
            (Value::Enum(got), Value::Enum(wanted))
                if got.def.name == wanted.def.name && got.variant == wanted.variant =>
            {
                for (at, (got, wanted)) in got.values.iter().zip(&wanted.values).enumerate() {
                    self.inside(got, wanted, path, |path| {
                        let _ = write!(path, "({at})");
                    });
                }
            }
            _ => self.note(path, || {
                let [wanted, got] = [expected, actual].map(|value| clipped(&format!("{value:?}")));
                format!("expected {wanted}, got {got}")
            }),
        }
    }

    fn inside(
        &mut self,
        actual: &Value,
        expected: &Value,
        path: &mut String,
        step: impl FnOnce(&mut String),
    ) {
        let long = path.len();
        step(path);
        self.compare(actual, expected, path);
        path.truncate(long);
    }

    fn items(&mut self, got: &[Value], wanted: &[Value], path: &mut String) {
        if got.len() != wanted.len() {
            let same = |(a, b): &(&Value, &Value)| equal(a, b) == Some(true);
            let at = got.iter().zip(wanted).take_while(same).count();
            self.note(path, || {
                let part = |items: &[Value]| {
                    items.get(at).map_or_else(
                        || "nothing".to_string(),
                        |item| clipped(&format!("{item:?}")),
                    )
                };
                let s = if wanted.len() == 1 { "" } else { "s" };
                format!(
                    "expected {} item{s}, got {}; [{at}] should be {}, got {}",
                    wanted.len(),
                    got.len(),
                    part(wanted),
                    part(got)
                )
            });
            return;
        }
        for (at, (got, wanted)) in got.iter().zip(wanted).enumerate() {
            self.inside(got, wanted, path, |path| {
                let _ = write!(path, "[{at}]");
            });
        }
    }

    fn fields(&mut self, got: &Record, wanted: &Record, path: &mut String) {
        let step = |name: &str, path: &mut String| {
            let _ = write!(path, ".{name}");
        };
        for (name, value) in wanted.iter() {
            if let Some(got) = got.get(name) {
                self.inside(&got, value, path, |path| step(name, path));
            } else {
                let long = path.len();
                step(name, path);
                self.note(path, || {
                    format!("expected {}, got no field", clipped(&format!("{value:?}")))
                });
                path.truncate(long);
            }
        }
        for (name, value) in got.iter() {
            if wanted.position(name).is_none() {
                let long = path.len();
                step(name, path);
                self.note(path, || {
                    format!("expected no field, got {}", clipped(&format!("{value:?}")))
                });
                path.truncate(long);
            }
        }
    }
}

fn window(text: &[char], at: usize) -> String {
    let from = at.saturating_sub(AROUND);
    let to = (at + AROUND).min(text.len());
    let part: String = text[from..to].iter().collect();
    let shown = format!("{part:?}");
    let before = if from > 0 { "..." } else { "" };
    let after = if to < text.len() { "..." } else { "" };
    format!("\"{before}{}{after}\"", &shown[1..shown.len() - 1])
}

pub fn texts(got: &str, wanted: &str) -> String {
    let (line, before) = parting(got, wanted);
    let of = |text: &str| -> Vec<char> {
        let line = text.split('\n').nth(line);
        line.unwrap_or_default().chars().collect()
    };
    let shown = |text: &str| {
        if text.split('\n').count() <= line {
            "the end".to_string()
        } else {
            window(&of(text), before)
        }
    };
    let mut out = format!("expected {}, got {}", shown(wanted), shown(got));
    if wanted.contains('\n') || got.contains('\n') {
        let _ = write!(out, " on line {} of the text", line + 1);
        out.push_str(&changed_lines(got, wanted));
    } else {
        let _ = write!(out, " from character {}", before + 1);
    }
    out
}

fn parting(got: &str, wanted: &str) -> (usize, usize) {
    let (mut got, mut wanted) = (got.split('\n'), wanted.split('\n'));
    let mut line = 0;
    loop {
        match (got.next(), wanted.next()) {
            (Some(a), Some(b)) if a == b => line += 1,
            (Some(a), Some(b)) => {
                let same = a.chars().zip(b.chars()).take_while(|(a, b)| a == b);
                return (line, same.count());
            }
            _ => return (line, 0),
        }
    }
}

fn changed_lines(got: &str, wanted: &str) -> String {
    let (got, wanted): (Vec<&str>, Vec<&str>) =
        (got.split('\n').collect(), wanted.split('\n').collect());
    let head = got.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
    let tail = got[head..]
        .iter()
        .rev()
        .zip(wanted[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (got_part, wanted_part) = (
        &got[head..got.len() - tail],
        &wanted[head..wanted.len() - tail],
    );
    let mut lines: Vec<(char, &str)> = got[head.saturating_sub(CONTEXT)..head]
        .iter()
        .map(|line| (' ', *line))
        .collect();
    lines.extend(edits(got_part, wanted_part));
    let end = got.len() - tail;
    lines.extend(
        got[end..(end + CONTEXT).min(got.len())]
            .iter()
            .map(|line| (' ', *line)),
    );
    let mut out = String::new();
    for (mark, line) in lines.iter().take(MOST_LINES) {
        let _ = write!(out, "\n  {mark} {}", clipped_line(line));
    }
    if lines.len() > MOST_LINES {
        let _ = write!(out, "\n  ... {} more lines", lines.len() - MOST_LINES);
    }
    out
}

fn clipped_line(line: &str) -> String {
    let long = line.chars().count() > 200;
    let mut line: String = line.chars().take(200).collect();
    if long {
        line.push_str("...");
    }
    line
}

fn edits<'a>(got: &[&'a str], wanted: &[&'a str]) -> Vec<(char, &'a str)> {
    let removed = |lines: &[&'a str]| lines.iter().map(|line| ('-', *line)).collect::<Vec<_>>();
    let added = |lines: &[&'a str]| lines.iter().map(|line| ('+', *line)).collect::<Vec<_>>();
    if got.len().max(wanted.len()) > MOST_COMPARED {
        return [removed(wanted), added(got)].concat();
    }
    let wide = got.len() + 1;
    let mut common = vec![0u16; wide * (wanted.len() + 1)];
    for w in (0..wanted.len()).rev() {
        for g in (0..got.len()).rev() {
            common[w * wide + g] = if wanted[w] == got[g] {
                common[(w + 1) * wide + g + 1] + 1
            } else {
                common[(w + 1) * wide + g].max(common[w * wide + g + 1])
            };
        }
    }
    let (mut w, mut g) = (0, 0);
    let mut out = Vec::new();
    while w < wanted.len() && g < got.len() {
        if wanted[w] == got[g] {
            out.push((' ', got[g]));
            (w, g) = (w + 1, g + 1);
        } else if common[(w + 1) * wide + g] >= common[w * wide + g + 1] {
            out.push(('-', wanted[w]));
            w += 1;
        } else {
            out.push(('+', got[g]));
            g += 1;
        }
    }
    out.extend(removed(&wanted[w..]));
    out.extend(added(&got[g..]));
    out
}

#[cfg(test)]
mod tests {
    use crate::testing::error;

    fn failing(actual: &str, expected: &str) -> String {
        error(&format!("assert_eq({actual}, {expected})")).message
    }

    #[test]
    fn short_values_are_shown_whole() {
        assert_eq!(failing("[1, 2]", "[1, 3]"), "expected [1, 3], got [1, 2]");
        assert_eq!(failing("\"a\"", "\"b\""), "expected \"b\", got \"a\"");
        assert_eq!(failing("1", "\"b\""), "expected \"b\", got 1");
    }

    #[test]
    fn long_lists_and_records_say_where_they_part() {
        let users = |name: &str, age: u32| {
            format!(
                "[{{name: \"Ada Lovelace\", tags: [1, 2]}}, {{name: \"{name}\", tags: [1, {age}]}}, {{name: \"Alan Turing\", tags: []}}]"
            )
        };
        assert_eq!(
            failing(&users("Grace", 3), &users("Grace", 4)),
            "expected 4, got 3 at [1].tags[1]"
        );
        assert_eq!(
            failing(&users("Grace", 3), &users("Edsger", 4)),
            "expected \"Edsger\", got \"Grace\" from character 1 at [1].name, and 1 more place"
        );
        assert_eq!(
            failing("range(100)", "range(99)"),
            "expected 99 items, got 100; [99] should be nothing, got 99"
        );
        let wide = "a_long_name: 1, another_long_name: 2, the_last_long_name: 3";
        assert_eq!(
            failing(&format!("{{{wide}, more: 4}}"), &format!("{{{wide}}}")),
            "expected no field, got 4 at more"
        );
        assert_eq!(
            failing(
                &format!("{{all: {{{wide}}}}}"),
                &format!("{{all: {{{wide}, more: 4}}}}")
            ),
            "expected 4, got no field at all.more"
        );
    }

    #[test]
    fn structs_and_enums_say_where_they_part() {
        let source = "enum Shape {\n    Circle(number)\n    Box(list<number>)\n}\nstruct Card {\n    title: string\n    shape: Shape\n}\nlet a = Card { title: \"a title that takes some room\", shape: Shape.Box([1, 2, 3]) }\nlet b = Card { title: \"a title that takes some room\", shape: Shape.Box([1, 5, 3]) }\nassert_eq(a, b)";
        assert_eq!(error(source).message, "expected 5, got 2 at shape(0)[1]");
    }

    #[test]
    fn long_texts_say_where_they_part() {
        let text = "x".repeat(70);
        assert_eq!(
            failing(
                &format!("\"{text}ab{text}\""),
                &format!("\"{text}cb{text}\"")
            ),
            format!(
                "expected \"...{0}cb{1}...\", got \"...{0}ab{1}...\" from character 71",
                "x".repeat(20),
                "x".repeat(18)
            )
        );
        assert_eq!(
            failing(
                "\"one\\ntwo\\nthree\\nfour\"",
                "\"one\\n2\\nthree\\nthree and a half\\nfour\""
            ),
            "expected \"2\", got \"two\" on line 2 of the text\n    one\n  - 2\n  + two\n    three\n  - three and a half\n    four"
        );
        assert_eq!(
            failing("\"one\"", "\"one\\ntwo\""),
            "expected \"two\", got the end on line 2 of the text\n    one\n  - two"
        );
    }

    #[test]
    fn a_long_difference_is_cut() {
        let message = failing(
            "range(3000).map(fn(n) { return \"${n}\" }).join(\"\\n\")",
            "range(3000).map(fn(n) { return \"${n + 1}\" }).join(\"\\n\")",
        );
        assert_eq!(message.lines().count(), 1 + super::MOST_LINES + 1);
        let message = failing(
            "range(300).map(fn(n) { return \"${n}\" }).join(\"\\n\")",
            "range(300).map(fn(n) { return \"${n * 3 + 1}\" }).join(\"\\n\")",
        );
        assert_eq!(message.lines().count(), 1 + super::MOST_LINES + 1);
    }
}
