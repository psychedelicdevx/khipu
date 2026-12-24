use std::fmt::Write;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;

static JSON: AtomicBool = AtomicBool::new(false);
static COLOR: AtomicBool = AtomicBool::new(false);

pub fn set_color(on: bool) {
    COLOR.store(on, Ordering::Relaxed);
}

#[must_use]
pub fn color() -> bool {
    COLOR.load(Ordering::Relaxed) || std::io::stderr().is_terminal()
}

pub fn set_json(on: bool) {
    JSON.store(on, Ordering::Relaxed);
}

#[must_use]
pub fn json() -> bool {
    JSON.load(Ordering::Relaxed)
}

#[must_use]
pub fn plain(message: &str) -> String {
    if json() {
        json!({ "kind": "error", "message": message }).to_string()
    } else {
        message.to_string()
    }
}

#[derive(Debug, Clone)]
pub struct Error {
    pub line: usize,
    pub message: String,
    pub file: Option<PathBuf>,
    pub column: Option<(usize, usize)>,
    pub calls: Option<Box<Calls>>,
    pub stage: Option<Stage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Syntax,
    Type,
    Compile,
    Hole,
}

#[derive(Debug, Clone, Default)]
pub struct Calls {
    pub locals: Vec<(String, String)>,
    pub shown: Vec<Call>,
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub function: String,
    pub args: Vec<(Option<String>, String)>,
    pub line: usize,
    pub repeats: usize,
}

impl std::fmt::Display for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "in {}(", self.function)?;
        for (index, (name, value)) in self.args.iter().enumerate() {
            let comma = if index == 0 { "" } else { ", " };
            match name {
                Some(name) => write!(f, "{comma}{name} = {value}")?,
                None => write!(f, "{comma}{value}")?,
            }
        }
        write!(f, ")")?;
        if self.line > 0 {
            write!(f, ", called on line {}", self.line)?;
        }
        if self.repeats > 0 {
            let place = if self.line > 0 {
                format!(" from line {}", self.line)
            } else {
                String::new()
            };
            let calls = if self.repeats == 1 { "call" } else { "calls" };
            write!(
                f,
                ", after {} more {calls} to {}{place}",
                self.repeats, self.function
            )?;
        }
        Ok(())
    }
}

impl Error {
    pub fn new(line: usize, message: impl Into<String>) -> Self {
        Error {
            line,
            message: message.into(),
            file: None,
            column: None,
            calls: None,
            stage: None,
        }
    }

    #[must_use]
    pub fn needs(&self) -> Option<String> {
        if self.message.ends_with(crate::parser::HOLE) {
            return Some(format!("the '?' on line {}", self.line));
        }
        self.message
            .trim_start_matches("in a spawned task: ")
            .strip_suffix(crate::parser::UNWRITTEN)
            .filter(|name| !name.contains(' '))
            .map(str::to_string)
    }

    #[must_use]
    pub fn found_by(mut self, stage: Stage) -> Self {
        if self.stage.is_none() {
            self.stage = Some(stage);
        }
        self
    }

    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self.stage {
            Some(Stage::Syntax) => "syntax",
            Some(Stage::Type) => "type",
            Some(Stage::Compile) => "compile",
            Some(Stage::Hole) => "hole",
            None => "runtime",
        }
    }

    #[must_use]
    pub fn code(&self) -> Option<&'static str> {
        if self.stage == Some(Stage::Hole) {
            return None;
        }
        crate::codes::code(&self.message, self.kind())
    }

    #[must_use]
    pub fn heading(&self) -> String {
        match (self.stage, self.code()) {
            (Some(Stage::Hole), _) => "hole:".to_string(),
            (_, Some(code)) => format!("error[{code}]:"),
            (_, None) => "error:".to_string(),
        }
    }

    pub fn report(&self, path: &str, source: &str) -> String {
        if json() {
            self.to_json(path, source).to_string()
        } else {
            self.render(path, source)
        }
    }

    pub fn to_json(&self, path: &str, source: &str) -> serde_json::Value {
        let (path, source) = self.source_of(path, source);
        let text = source.lines().nth(self.line.wrapping_sub(1));
        let mut out = json!({
            "kind": self.kind(),
            "message": self.message,
            "file": path,
            "line": self.line,
        });
        if let Some(code) = self.code() {
            out["code"] = json!(code);
        }
        if let Some(text) = text {
            if let Some(edit) = crate::codes::edit(&self.message, text) {
                out["edit"] = edit;
            }
            let (start, width) = self.span(text);
            out["column"] = json!(start + 1);
            out["width"] = json!(width);
            out["source"] = json!(text);
        }
        if let Some(calls) = &self.calls {
            let shown: Vec<_> = calls
                .shown
                .iter()
                .map(|call| {
                    let args: Vec<_> = call
                        .args
                        .iter()
                        .map(|(name, value)| json!({ "name": name, "value": value }))
                        .collect();
                    json!({
                        "function": call.function,
                        "args": args,
                        "line": call.line,
                        "repeats": call.repeats,
                    })
                })
                .collect();
            if !calls.locals.is_empty() {
                let locals: Vec<_> = calls
                    .locals
                    .iter()
                    .map(|(name, value)| json!({ "name": name, "value": value }))
                    .collect();
                out["locals"] = json!(locals);
            }
            if !shown.is_empty() {
                out["calls"] = json!(shown);
                out["more_calls"] = json!(calls.more);
            }
        }
        out
    }

    fn source_of(&self, path: &str, source: &str) -> (String, std::borrow::Cow<'_, str>) {
        let module = self.file.as_ref().and_then(|file| {
            let packed = crate::pack::source(file).map(String::from);
            let source = packed.or_else(|| std::fs::read_to_string(file).ok())?;
            Some((display(file), source))
        });
        match module {
            Some((path, source)) => (path, source.into()),
            None => (path.to_string(), source.to_string().into()),
        }
    }

    fn span(&self, text: &str) -> (usize, usize) {
        self.column
            .filter(|&(start, _)| start <= text.chars().count())
            .unwrap_or_else(|| underline(text, &self.message))
    }

    #[must_use]
    pub fn at(mut self, column: Option<(usize, usize)>) -> Self {
        self.column = column;
        self
    }

    #[must_use]
    pub fn place(&self, path: &str) -> String {
        let path = self
            .file
            .as_deref()
            .map_or_else(|| path.to_string(), display);
        format!("{path}:{}", self.line)
    }

    pub fn render(&self, path: &str, source: &str) -> String {
        let mut out = self.render_place(path, source);
        let pad = " ".repeat(self.line.to_string().len());
        let Some(calls) = &self.calls else {
            return out;
        };
        if !calls.locals.is_empty() {
            let locals: Vec<_> = calls
                .locals
                .iter()
                .map(|(name, value)| format!("{name} = {value}"))
                .collect();
            let _ = write!(out, "\n{pad} = with {}", locals.join(", "));
        }
        for call in &calls.shown {
            let _ = write!(out, "\n{pad} = {call}");
        }
        if calls.more > 0 {
            let _ = write!(out, "\n{pad} = and {} more calls", calls.more);
        }
        out
    }

    fn render_place(&self, path: &str, source: &str) -> String {
        let (path, source) = self.source_of(path, source);
        let color = color();
        let paint = |code: &str, text: &str| {
            if color {
                format!("\x1b[{code}m{text}\x1b[0m")
            } else {
                text.to_string()
            }
        };

        let mut out = format!(
            "{} {}\n",
            paint(
                if self.stage == Some(Stage::Hole) {
                    "1;33"
                } else {
                    "1;31"
                },
                &self.heading()
            ),
            paint("1", &self.message)
        );
        let Some(text) = source.lines().nth(self.line.wrapping_sub(1)) else {
            let _ = write!(out, "  --> {path}:{}", self.line);
            return out;
        };
        let number = self.line.to_string();
        let pad = " ".repeat(number.len());
        let (start, width) = self.span(text);
        let bar = paint("1;34", "|");
        let _ = writeln!(out, "{pad}{} {path}:{}", paint("1;34", "-->"), self.line);
        let _ = writeln!(out, "{pad} {bar}");
        let _ = writeln!(out, "{} {bar} {text}", paint("1;34", &number));
        let marks = format!("{}{}", " ".repeat(start), "^".repeat(width));
        let _ = write!(out, "{pad} {bar} {}", paint("1;31", &marks));
        out
    }
}

#[must_use]
pub fn display(file: &std::path::Path) -> String {
    let here = std::env::current_dir().ok();
    let relative = here.as_ref().and_then(|dir| file.strip_prefix(dir).ok());
    relative.unwrap_or(file).display().to_string()
}

fn quoted(message: &str) -> Option<&str> {
    let after = match message.find("got '") {
        Some(at) => &message[at + 5..],
        None => &message[message.find('\'')? + 1..],
    };
    Some(&after[..after.find('\'')?]).filter(|word| !word.is_empty())
}

#[must_use]
pub fn underline(text: &str, message: &str) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let indent = chars.iter().take_while(|c| c.is_whitespace()).count();
    let whole = (indent, chars.len().saturating_sub(indent).max(1));
    if message.contains("end of line") || message.contains("end of input") {
        return (chars.len(), 1);
    }
    let Some(word) = quoted(message) else {
        return whole;
    };
    let target: Vec<char> = word.chars().collect();
    let is_name = |c: &char| c.is_alphanumeric() || *c == '_';
    let wordy = target.iter().all(is_name);
    let found: Vec<usize> = (0..chars.len())
        .filter(|&at| {
            chars[at..].starts_with(&target)
                && (!wordy
                    || ((at == 0 || !is_name(&chars[at - 1]))
                        && chars.get(at + target.len()).is_none_or(|c| !is_name(c))))
        })
        .collect();
    found.first().map_or(whole, |&at| (at, target.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_at_the_quoted_name() {
        let error = Error::new(2, "'total' should be number, got string").found_by(Stage::Type);
        let shown = error.render("main.kp", "let a = 1\nlet total: number = \"x\"\n");
        assert_eq!(
            shown,
            "error[K301]: 'total' should be number, got string\n \
             --> main.kp:2\n  |\n2 | let total: number = \"x\"\n  |     ^^^^^"
        );
    }

    #[test]
    fn prefers_what_was_found() {
        let (start, width) = underline("let x = (1 + 2", "expected ')', got 'x'");
        assert_eq!((start, width), (4, 1));
    }

    #[test]
    fn matches_whole_words_only() {
        assert_eq!(underline("let ab = a", "'a' is not defined"), (9, 1));
    }

    #[test]
    fn a_column_wins_over_the_quoted_name() {
        let error = Error::new(1, "parameter 'a' is listed twice").at(Some((8, 1)));
        assert!(
            error
                .render("main.kp", "fn f(a, a) {")
                .ends_with("|         ^")
        );
    }

    #[test]
    fn points_past_a_line_that_stops_early() {
        assert_eq!(
            underline("let x = (1", "expected ')', got end of line"),
            (10, 1)
        );
    }

    #[test]
    fn underlines_the_line_without_a_name() {
        assert_eq!(underline("    print(1 / 0)", "division by zero"), (4, 12));
    }
}
