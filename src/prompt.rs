use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::api::{BUILTINS, Item, outline};
use crate::error::{Error, plain};
use crate::format::format;
use crate::interpreter::{Interpreter, Value};
use crate::interrupt;
use crate::line::{Editor, Helper, Read};
use crate::parser::{Block, Expr, Parser};
use crate::property::{Node, visit_block};

const LINES: usize = 25;
const CHARACTERS: usize = 2000;

const COMMANDS: [(&str, &str, &str); 9] = [
    (
        "type",
        "expression",
        "the type of an expression, without running it",
    ),
    (
        "doc",
        "name",
        "the signature of a function, struct or method: :doc Http.get",
    ),
    ("time", "code", "runs the code and says how long it took"),
    ("load", "file.kp", "runs a file as if it were typed here"),
    (
        "save",
        "file.kp",
        "writes what ran without an error to a new file",
    ),
    ("all", "", "the last value in full, however long"),
    ("reset", "", "forgets everything that was defined"),
    ("help", "", "this list"),
    ("quit", "", "ends the prompt, as Ctrl-D does"),
];

const KEYS: &str = "
  _             the last value
  Tab           completes a name, or lists what fits
  Enter         runs the code, or goes on while a bracket is open
  Alt-Enter     goes on with another line
  Up, Down      earlier lines
  Ctrl-R        searches the earlier lines
  Ctrl-C        gives up the line, or stops the program; twice ends the prompt";

struct Piece {
    first: usize,
    lines: usize,
    path: Option<String>,
}

struct Entry {
    text: String,
    needs_last: bool,
}

struct Session {
    interpreter: Interpreter,
    text: String,
    lines: usize,
    pieces: Vec<Piece>,
    ran: Vec<Entry>,
    last: Option<Value>,
}

type Said = Result<String, String>;

pub fn run() -> std::io::Result<()> {
    println!(
        "Khipu {}. :help lists the commands, Ctrl-D ends.",
        env!("CARGO_PKG_VERSION")
    );
    interrupt::listen()?;
    crate::task::keep_failures(crate::task::next_id());
    let mut editor = Editor::new(history());
    let mut session = Session::new();
    loop {
        let entry = match editor.read("> ", "... ", &session)? {
            Read::Line(entry) => entry,
            Read::Stopped => continue,
            Read::Ended => return Ok(()),
        };
        editor.remember(&entry);
        if [":quit", ":q"].contains(&entry.trim()) {
            return Ok(());
        }
        interrupt::clear();
        crate::http::forget_shutdown();
        let said = session.enter(&entry);
        for failure in crate::task::failures() {
            eprintln!("{}", session.shown(failure));
        }
        match said {
            Ok(text) if text.is_empty() => {}
            Ok(text) => println!("{text}"),
            Err(text) => eprintln!("{text}"),
        }
    }
}

fn history() -> Option<PathBuf> {
    match std::env::var_os("KHIPU_HISTORY") {
        Some(file) => Some(file.into()).filter(|file: &PathBuf| !file.as_os_str().is_empty()),
        None => Some(Path::new(&std::env::var_os("HOME")?).join(".khipu/history")),
    }
}

impl Session {
    fn new() -> Self {
        Session {
            interpreter: Interpreter::new(),
            text: String::new(),
            lines: 0,
            pieces: Vec::new(),
            ran: Vec::new(),
            last: None,
        }
    }

    fn enter(&mut self, entry: &str) -> Said {
        let Some(command) = entry.trim().strip_prefix(':') else {
            return self.run(entry, None);
        };
        let (word, rest) = command
            .split_once(char::is_whitespace)
            .unwrap_or((command, ""));
        let rest = rest.trim();
        let known = COMMANDS.iter().find(|(name, ..)| *name == word);
        if let Some((_, needs, _)) = known
            && needs.is_empty() != rest.is_empty()
        {
            return Err(plain(format!("usage: :{word} {needs}").trim_end()));
        }
        match word {
            "type" => self.type_of(rest),
            "doc" => self.doc(rest),
            "time" => {
                let started = Instant::now();
                let said = self.run(rest, None);
                let took = started.elapsed();
                said.map(|text| {
                    let gap = if text.is_empty() { "" } else { "\n" };
                    format!("{text}{gap}took {took:.1?}")
                })
            }
            "load" => {
                let source = std::fs::read_to_string(rest)
                    .map_err(|error| plain(&format!("could not read {rest}: {error}")))?;
                self.run(&source, Some(rest))
            }
            "save" => self.save(rest),
            "all" => Ok(self.last.as_ref().map(Value::to_string).unwrap_or_default()),
            "reset" => {
                *self = Session::new();
                Ok(String::new())
            }
            "help" => Ok(help()),
            _ => Err(plain(&format!(
                "there is no command ':{word}', :help lists them"
            ))),
        }
    }

    fn parse(&mut self, source: &str, path: Option<&str>) -> Result<Block, String> {
        let first = self.lines;
        self.text.push_str(source);
        if !source.ends_with('\n') {
            self.text.push('\n');
        }
        let lines = source.lines().count();
        self.lines += lines;
        self.pieces.push(Piece {
            first,
            lines,
            path: path.map(str::to_string),
        });
        Parser::parse_after(source, first).map_err(|error| self.shown(error))
    }

    fn run(&mut self, source: &str, path: Option<&str>) -> Said {
        self.interpreter.checker.files.forget();
        let program = self.parse(source, path)?;
        let given = match self.interpreter.run(&program) {
            Ok(given) => given,
            Err(error) => {
                if error.message.starts_with("deadlock:")
                    && let Some(first) = crate::task::failures().into_iter().next()
                {
                    return Err(self.shown(first));
                }
                return Err(self.shown(error));
            }
        };
        self.ran.push(Entry {
            text: source.trim_end().to_string(),
            needs_last: reads_last(&program),
        });
        let Some(value) = given.filter(|value| !matches!(value, Value::None)) else {
            return Ok(String::new());
        };
        self.interpreter.remember(&value);
        let shown = cut(&value.to_string());
        self.last = Some(value);
        Ok(format!("= {shown}"))
    }

    fn shown(&self, mut error: Error) -> String {
        let at = self
            .pieces
            .partition_point(|piece| piece.first < error.line);
        let piece = at.checked_sub(1).map(|at| &self.pieces[at]);
        if error.message == interrupt::STOPPED && error.file.is_none() {
            return match piece {
                Some(piece) if piece.lines > 1 => {
                    format!("stopped on line {}", error.line - piece.first)
                }
                _ => interrupt::STOPPED.to_string(),
            };
        }
        let Some((piece, path)) = piece.and_then(|piece| Some((piece, piece.path.as_ref()?)))
        else {
            return error.report("repl", &self.text);
        };
        let here = |line: usize| match line > piece.first {
            true => line - piece.first,
            false => line,
        };
        error.line = here(error.line);
        if let Some(calls) = &mut error.calls {
            for call in &mut calls.shown {
                call.line = here(call.line);
            }
        }
        let lines = self.text.lines().skip(piece.first).take(piece.lines);
        error.report(path, &lines.collect::<Vec<_>>().join("\n"))
    }

    fn type_of(&mut self, source: &str) -> Said {
        let program = self.parse(source, None)?;
        match self.interpreter.checker.type_of(&program) {
            Ok(Some(ty)) => Ok(ty.to_string()),
            Ok(None) => Err(plain("that is not an expression, so it has no type")),
            Err(error) => Err(self.shown(error)),
        }
    }

    fn doc(&mut self, name: &str) -> Said {
        let own = format(&self.text).map(|text| outline(&text));
        let builtins = BUILTINS.iter().map(|&(name, text)| Item {
            name: name.to_string(),
            text: text.to_string(),
        });
        let mut items: Vec<Item> = builtins.collect();
        items.extend(outline(crate::stdlib::PRELUDE));
        let (owner, member) = match name.split_once('.') {
            Some((owner, member)) => (owner, Some(member)),
            None => (name, None),
        };
        let mut found = own.unwrap_or_default();
        found.retain(|item| item.name == owner);
        found.drain(..found.len().saturating_sub(1));
        if found.is_empty() {
            let known = items.iter().any(|item| item.name == owner);
            let kind = match known {
                true => owner.to_string(),
                false => self.kind_of(owner)?,
            };
            found.extend(items.into_iter().filter(|item| item.name == kind));
        }
        let texts: Vec<String> = match member {
            None => found.into_iter().map(|item| item.text).collect(),
            Some(member) => found
                .iter()
                .filter_map(|item| method(&item.text, member))
                .collect(),
        };
        if texts.is_empty() {
            return Err(plain(&format!("there is nothing called '{name}'")));
        }
        Ok(texts.join("\n"))
    }

    fn kind_of(&mut self, name: &str) -> Said {
        let ty = Parser::parse(name)
            .ok()
            .and_then(|program| self.interpreter.checker.type_of(&program).ok()?)
            .ok_or_else(|| plain(&format!("there is nothing called '{name}'")))?;
        let shown = ty.to_string();
        let kind = shown.split(['<', '?']).next().unwrap_or_default();
        Ok(kind.to_string())
    }

    fn save(&self, path: &str) -> Said {
        use std::io::Write;
        let (left_out, kept): (Vec<&Entry>, Vec<&Entry>) =
            self.ran.iter().partition(|entry| entry.needs_last);
        let mut text = kept
            .iter()
            .map(|entry| entry.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        if let Ok(formatted) = format(&text) {
            text = formatted;
        }
        std::fs::File::create_new(path)
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .map_err(|error| plain(&format!("could not write {path}: {error}")))?;
        Ok(match left_out.len() {
            0 => format!("wrote {path}"),
            1 => format!("wrote {path}, without 1 entry that uses _"),
            many => format!("wrote {path}, without {many} entries that use _"),
        })
    }
}

fn help() -> String {
    let mut out = String::new();
    for (name, needs, does) in COMMANDS {
        let form = format!(":{name} {needs}");
        out.push_str(&format!("  {form:<18}{does}\n"));
    }
    out + KEYS
}

fn method(text: &str, member: &str) -> Option<String> {
    if let Some(rest) = text.strip_prefix("fn ") {
        let name = rest.split(['(', '<']).next()?;
        return (name.split_once('.')?.1 == member).then(|| text.to_string());
    }
    let mut lines = text.lines().skip_while(|line| {
        let name = line
            .strip_prefix("    fn ")
            .or_else(|| line.strip_prefix("    "));
        name.and_then(|rest| rest.split(['(', '<', ':', ',']).next()) != Some(member)
    });
    let mut found = vec![lines.next()?];
    found.extend(lines.take_while(|line| line.starts_with("        ")));
    let shown: Vec<&str> = found.iter().map(|line| &line[4..]).collect();
    Some(shown.join("\n"))
}

fn reads_last(program: &Block) -> bool {
    let mut reads = false;
    visit_block(program, &mut |node| {
        reads |= matches!(node, Node::Expr(Expr::Variable(name)) if name == "_");
        true
    });
    reads
}

fn cut(text: &str) -> String {
    let count = text.chars().count();
    let lines = text.lines().count();
    if count <= CHARACTERS && lines <= LINES {
        return text.to_string();
    }
    let short: String = text.chars().take(CHARACTERS).collect();
    let short: Vec<&str> = short.lines().take(LINES).collect();
    format!(
        "{}...\n({count} characters in all, :all shows them)",
        short.join("\n")
    )
}

impl Helper for Session {
    fn open(&self, text: &str) -> usize {
        if text.starts_with(':') && !text.starts_with(":time ") {
            return 0;
        }
        painted(text).1
    }

    fn colours(&self, text: &str) -> Vec<u8> {
        painted(text).0
    }

    fn complete(&self, before: &str) -> (usize, Vec<String>) {
        if let Some(word) = before.strip_prefix(':')
            && !word.contains(' ')
        {
            let names = COMMANDS.iter().map(|(name, ..)| (*name).to_string());
            return fitting(word, names);
        }
        if let Some(path) = [":load ", ":save "]
            .iter()
            .find_map(|command| before.strip_prefix(command))
        {
            return files(path);
        }
        let word = &before[before.trim_end_matches(of_name).len()..];
        let line = before.matches('\n').count();
        let column = before.rsplit('\n').next().unwrap_or("").chars().count();
        let checker = self.interpreter.checker.with_everything();
        let mut names = crate::lsp::names_at(checker, before, line, column);
        let of_a_value = before[..before.len() - word.len()].ends_with('.');
        if !of_a_value {
            let mut words: Vec<&str> = before.split(|c| !of_name(c)).collect();
            words.pop();
            names.extend(
                words
                    .into_iter()
                    .filter(|word| !word.starts_with(|c: char| c.is_ascii_digit()))
                    .map(str::to_string),
            );
        }
        fitting(word, names.into_iter())
    }
}

fn of_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn fitting(word: &str, names: impl Iterator<Item = String>) -> (usize, Vec<String>) {
    let mut found: Vec<String> = names
        .filter(|name| !name.is_empty() && name.starts_with(word))
        .collect();
    found.sort_unstable();
    found.dedup();
    (word.chars().count(), found)
}

fn files(path: &str) -> (usize, Vec<String>) {
    let (folder, name) = match path.rfind('/') {
        Some(at) => path.split_at(at + 1),
        None => ("", path),
    };
    let shown = if folder.is_empty() { "." } else { folder };
    let entries = std::fs::read_dir(shown).into_iter().flatten().flatten();
    let names = entries.filter_map(|entry| {
        let found = entry.file_name().into_string().ok()?;
        if entry.path().is_dir() {
            return Some(found + "/");
        }
        Some(found).filter(|found| found.ends_with(".kp"))
    });
    fitting(
        name,
        names.filter(|found| name.starts_with('.') || !found.starts_with('.')),
    )
}

const COMMENT: u8 = 90;
const TEXT: u8 = 32;
const TYPE: u8 = 33;
const KEYWORD: u8 = 35;
const NUMBER: u8 = 36;

fn painted(text: &str) -> (Vec<u8>, usize) {
    let mut paint = Paint {
        chars: text.chars().collect(),
        colours: Vec::new(),
        at: 0,
        open: 0,
    };
    paint.colours.resize(paint.chars.len(), 0);
    paint.code(false);
    (paint.colours, paint.open)
}

struct Paint {
    chars: Vec<char>,
    colours: Vec<u8>,
    at: usize,
    open: usize,
}

impl Paint {
    fn take(&mut self, count: usize, colour: u8) {
        let end = (self.at + count).min(self.chars.len());
        self.colours[self.at..end].fill(colour);
        self.at = end;
    }

    fn while_it(&self, fits: impl Fn(char) -> bool) -> usize {
        let rest = self.chars[self.at..].iter();
        rest.take_while(|c| fits(**c)).count()
    }

    fn code(&mut self, inside_text: bool) {
        let outside = self.open;
        while let Some(&c) = self.chars.get(self.at) {
            let next = self.chars.get(self.at + 1).copied();
            match c {
                '/' if next == Some('/') => self.take(self.while_it(|c| c != '\n'), COMMENT),
                '\n' if inside_text => return,
                '}' if inside_text && self.open == outside => return,
                '"' => self.text(),
                '(' | '[' | '{' => {
                    self.open += 1;
                    self.at += 1;
                }
                ')' | ']' | '}' => {
                    self.open = self.open.saturating_sub(1);
                    self.at += 1;
                }
                '0'..='9' => {
                    self.take(self.while_it(of_name), NUMBER);
                    let part = |c: Option<&char>| c.is_some_and(char::is_ascii_digit);
                    if self.chars.get(self.at) == Some(&'.') && part(self.chars.get(self.at + 1)) {
                        self.take(1, NUMBER);
                    }
                }
                c if c.is_alphabetic() || c == '_' => {
                    let count = self.while_it(of_name);
                    let word: String = self.chars[self.at..self.at + count].iter().collect();
                    let colour = if crate::lsp::KEYWORDS.contains(&word.as_str()) {
                        KEYWORD
                    } else if c.is_uppercase() {
                        TYPE
                    } else {
                        0
                    };
                    self.take(count, colour);
                }
                _ => self.at += 1,
            }
        }
    }

    fn text(&mut self) {
        let outside = self.open;
        self.take(1, TEXT);
        while let Some(&c) = self.chars.get(self.at) {
            match (c, self.chars.get(self.at + 1)) {
                ('\n', _) => break,
                ('"', _) => {
                    self.take(1, TEXT);
                    break;
                }
                ('\\', Some(next)) if *next != '\n' => self.take(2, TEXT),
                ('$', Some('{')) => {
                    self.at += 2;
                    self.code(true);
                    self.open = outside;
                    if self.chars.get(self.at) == Some(&'}') {
                        self.at += 1;
                    }
                }
                _ => self.take(1, TEXT),
            }
        }
    }
}

#[cfg(test)]
mod tests;
