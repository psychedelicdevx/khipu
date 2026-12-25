use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, IsTerminal, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Mutex;

const KEPT: usize = 5000;
const SHOWN: usize = 100;
const INDENT: &str = "    ";

pub trait Helper {
    fn open(&self, _text: &str) -> usize {
        0
    }

    fn colours(&self, _text: &str) -> Vec<u8> {
        Vec::new()
    }

    fn complete(&self, _before: &str) -> (usize, Vec<String>) {
        (0, Vec::new())
    }
}

#[derive(Debug, PartialEq)]
pub enum Read {
    Line(String),
    Stopped,
    Ended,
}

#[derive(Default)]
pub struct Editor {
    entries: Vec<String>,
    file: Option<PathBuf>,
    killed: Vec<char>,
}

#[must_use]
pub fn fits() -> bool {
    io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && std::env::var_os("TERM").is_none_or(|term| term != "dumb")
}

impl Editor {
    #[must_use]
    pub fn new(file: Option<PathBuf>) -> Self {
        let text = file
            .as_ref()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        let mut entries: Vec<String> = text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        let many = entries.len() > 2 * KEPT;
        entries.drain(..entries.len().saturating_sub(KEPT));
        let editor = Editor {
            entries,
            file,
            killed: Vec::new(),
        };
        if many {
            editor.shorten();
        }
        editor
    }

    fn shorten(&self) {
        let Some(file) = &self.file else { return };
        let fresh = file.with_extension(format!("{}.tmp", std::process::id()));
        let written = private(OpenOptions::new().write(true).create_new(true))
            .open(&fresh)
            .and_then(|mut out| {
                let lines: Vec<String> = self.entries.iter().map(|entry| stored(entry)).collect();
                out.write_all(lines.concat().as_bytes())
            })
            .and_then(|()| std::fs::rename(&fresh, file));
        if written.is_err() {
            let _ = std::fs::remove_file(&fresh);
        }
    }

    pub fn remember(&mut self, entry: &str) {
        let entry = entry.trim_end();
        if entry.is_empty()
            || entry.starts_with(' ')
            || self.entries.last().is_some_and(|e| e == entry)
        {
            return;
        }
        self.entries.push(entry.to_string());
        if let Some(file) = &self.file {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = private(OpenOptions::new().append(true).create(true))
                .open(file)
                .and_then(|mut out: File| out.write_all(stored(entry).as_bytes()));
        }
    }

    pub fn read(&mut self, prompt: &str, more: &str, helper: &dyn Helper) -> io::Result<Read> {
        raw()?;
        let mut out = io::stdout().lock();
        let _ = out.write_all(b"\x1b[?2004h");
        let mut edit = Edit::new(self, [prompt, more], helper, size);
        let read = edit.run(&mut io::stdin().lock(), &mut out);
        let _ = out.write_all(b"\x1b[?2004l");
        let _ = out.flush();
        restore();
        read
    }
}

fn private(options: &mut OpenOptions) -> &mut OpenOptions {
    options.mode(0o600)
}

fn stored(entry: &str) -> String {
    serde_json::json!(entry).to_string() + "\n"
}

static SAVED: Mutex<Option<libc::termios>> = Mutex::new(None);

fn saved() -> std::sync::MutexGuard<'static, Option<libc::termios>> {
    SAVED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn raw() -> io::Result<()> {
    // SAFETY: a `termios` is plain numbers, for which zeros are a value, and
    // `tcgetattr` writes only into the one it is given.
    let before = unsafe {
        let mut found: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(libc::STDIN_FILENO, &raw mut found) != 0 {
            return Err(io::Error::last_os_error());
        }
        found
    };
    let mut raw = before;
    raw.c_iflag &= !(libc::BRKINT | libc::ICRNL | libc::INPCK | libc::ISTRIP | libc::IXON);
    raw.c_lflag &= !(libc::ECHO | libc::ICANON | libc::IEXTEN | libc::ISIG);
    raw.c_cc[libc::VMIN] = 1;
    raw.c_cc[libc::VTIME] = 0;
    *saved() = Some(before);
    set(&raw)
}

fn set(mode: &libc::termios) -> io::Result<()> {
    // SAFETY: `tcsetattr` only reads the `termios`, which `tcgetattr` filled in.
    match unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSADRAIN, mode) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

pub fn restore() {
    if let Some(before) = saved().take() {
        let _ = set(&before);
    }
}

fn size() -> (usize, usize) {
    // SAFETY: a `winsize` is four numbers, for which zeros are a value, and
    // this request writes only into the one it is given.
    let found = unsafe {
        let mut found: libc::winsize = std::mem::zeroed();
        libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &raw mut found);
        found
    };
    let or = |given: u16, usual: usize| if given == 0 { usual } else { given.into() };
    (or(found.ws_col, 80).max(8), or(found.ws_row, 24))
}

#[must_use]
pub fn columns() -> usize {
    size().0
}

#[derive(Debug, PartialEq)]
enum Key {
    Char(char),
    Paste(String),
    Enter,
    NewLine,
    Tab,
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    Home,
    End,
    Backspace,
    Delete,
    KillWordLeft,
    KillWordRight,
    KillToStart,
    KillToEnd,
    Yank,
    Clear,
    Search,
    Suspend,
    Stop,
    Close,
    Other,
}

fn byte(input: &mut impl BufRead) -> io::Result<Option<u8>> {
    let mut one = [0];
    loop {
        match input.read(&mut one) {
            Ok(0) => return Ok(None),
            Ok(_) => return Ok(Some(one[0])),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

fn key(input: &mut impl BufRead) -> io::Result<Option<Key>> {
    let Some(first) = byte(input)? else {
        return Ok(None);
    };
    Ok(Some(match first {
        1 => Key::Home,
        2 => Key::Left,
        3 => Key::Stop,
        4 => Key::Close,
        5 => Key::End,
        6 => Key::Right,
        8 | 127 => Key::Backspace,
        9 => Key::Tab,
        10 | 13 => Key::Enter,
        11 => Key::KillToEnd,
        12 => Key::Clear,
        14 => Key::Down,
        16 => Key::Up,
        18 => Key::Search,
        21 => Key::KillToStart,
        23 => Key::KillWordLeft,
        25 => Key::Yank,
        26 => Key::Suspend,
        27 => escape(input)?,
        0..32 => Key::Other,
        _ => character(first, input)?.map_or(Key::Other, Key::Char),
    }))
}

fn character(first: u8, input: &mut impl BufRead) -> io::Result<Option<char>> {
    let more = match first {
        0..0x80 => 0,
        0xc0..0xe0 => 1,
        0xe0..0xf0 => 2,
        0xf0..0xf8 => 3,
        _ => return Ok(None),
    };
    let mut bytes = vec![first];
    for _ in 0..more {
        bytes.extend(byte(input)?);
    }
    let text = String::from_utf8(bytes).ok();
    Ok(text.and_then(|text| text.chars().next()))
}

fn escape(input: &mut impl BufRead) -> io::Result<Key> {
    let Some(kind) = byte(input)? else {
        return Ok(Key::Other);
    };
    match kind {
        b'[' | b'O' => {}
        b'b' => return Ok(Key::WordLeft),
        b'f' => return Ok(Key::WordRight),
        b'd' => return Ok(Key::KillWordRight),
        8 | 127 => return Ok(Key::KillWordLeft),
        10 | 13 => return Ok(Key::NewLine),
        _ => return Ok(Key::Other),
    }
    let mut code = String::new();
    let last = loop {
        match byte(input)? {
            Some(byte @ 0x40..=0x7e) => break byte,
            Some(byte) if code.len() < 16 => code.push(char::from(byte)),
            Some(_) => {}
            None => return Ok(Key::Other),
        }
    };
    let (code, held) = code.split_once(';').unwrap_or((&code, ""));
    Ok(match (last, code, !held.is_empty()) {
        (b'A', ..) => Key::Up,
        (b'B', ..) => Key::Down,
        (b'C', _, true) => Key::WordRight,
        (b'D', _, true) => Key::WordLeft,
        (b'C', ..) => Key::Right,
        (b'D', ..) => Key::Left,
        (b'H', ..) | (b'~', "1" | "7", _) => Key::Home,
        (b'F', ..) | (b'~', "4" | "8", _) => Key::End,
        (b'~', "3", true) => Key::KillWordRight,
        (b'~', "3", false) => Key::Delete,
        (b'~', "200", _) => Key::Paste(pasted(input)?),
        _ => Key::Other,
    })
}

fn pasted(input: &mut impl BufRead) -> io::Result<String> {
    const END: &[u8] = b"\x1b[201~";
    let mut bytes = Vec::new();
    while !bytes.ends_with(END) {
        match byte(input)? {
            Some(byte) => bytes.push(byte),
            None => break,
        }
    }
    let text = String::from_utf8_lossy(bytes.strip_suffix(END).unwrap_or(&bytes))
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', INDENT);
    Ok(text
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect())
}

struct Search {
    looked_for: String,
    found: Option<usize>,
    before: (Vec<char>, usize),
}

struct Edit<'a> {
    editor: &'a mut Editor,
    prompts: [&'a str; 2],
    helper: &'a dyn Helper,
    size: fn() -> (usize, usize),
    text: Vec<char>,
    at: usize,
    recalled: Option<usize>,
    draft: Vec<char>,
    search: Option<Search>,
    row: usize,
}

impl<'a> Edit<'a> {
    fn new(
        editor: &'a mut Editor,
        prompts: [&'a str; 2],
        helper: &'a dyn Helper,
        size: fn() -> (usize, usize),
    ) -> Self {
        Edit {
            editor,
            prompts,
            helper,
            size,
            text: Vec::new(),
            at: 0,
            recalled: None,
            draft: Vec::new(),
            search: None,
            row: 0,
        }
    }

    fn run(&mut self, input: &mut impl BufRead, out: &mut impl Write) -> io::Result<Read> {
        loop {
            self.draw(out)?;
            let Some(key) = key(input)? else {
                self.leave(out)?;
                return Ok(Read::Ended);
            };
            if let Some(read) = self.press(key, out)? {
                return Ok(read);
            }
        }
    }

    fn leave(&mut self, out: &mut impl Write) -> io::Result<()> {
        self.search = None;
        self.at = self.text.len();
        self.draw(out)?;
        self.row = 0;
        out.write_all(b"\r\n")
    }

    fn press(&mut self, key: Key, out: &mut impl Write) -> io::Result<Option<Read>> {
        let Some(key) = self.searched(key) else {
            return Ok(None);
        };
        match key {
            Key::Char(c) => self.typed(c),
            Key::Paste(text) => self.insert(&text),
            Key::Enter => {
                let done = !self.text[self.at..].contains(&'\n');
                let text: String = self.text.iter().collect();
                if !done || self.helper.open(&text) > 0 {
                    self.new_line();
                } else {
                    self.leave(out)?;
                    return Ok(Some(Read::Line(text)));
                }
            }
            Key::NewLine => self.new_line(),
            Key::Tab => self.complete(out)?,
            Key::Left => self.at = self.at.saturating_sub(1),
            Key::Right => self.at = (self.at + 1).min(self.text.len()),
            Key::WordLeft => self.at = self.word_left(),
            Key::WordRight => self.at = self.word_right(),
            Key::Up => self.up(),
            Key::Down => self.down(),
            Key::Home => self.at = self.line_start(),
            Key::End => self.at = self.line_end(),
            Key::Backspace => {
                if self.at > 0 {
                    self.at -= 1;
                    self.text.remove(self.at);
                }
            }
            Key::Delete => self.delete(),
            Key::KillWordLeft => self.kill(self.word_left(), self.at),
            Key::KillWordRight => self.kill(self.at, self.word_right()),
            Key::KillToStart => self.kill(self.line_start(), self.at),
            Key::KillToEnd => {
                let end = self.line_end();
                let joins = end == self.at && end < self.text.len();
                self.kill(self.at, end + usize::from(joins));
            }
            Key::Yank => {
                let killed: String = self.editor.killed.iter().collect();
                self.insert(&killed);
            }
            Key::Clear => {
                self.row = 0;
                out.write_all(b"\x1b[H\x1b[2J")?;
            }
            Key::Suspend => {
                self.leave(out)?;
                restore();
                let _ = signal_hook::low_level::raise(signal_hook::consts::SIGTSTP);
                raw()?;
            }
            Key::Stop => {
                self.leave(out)?;
                return Ok(Some(Read::Stopped));
            }
            Key::Close if self.text.is_empty() => {
                self.leave(out)?;
                return Ok(Some(Read::Ended));
            }
            Key::Close => self.delete(),
            Key::Search | Key::Other => {}
        }
        Ok(None)
    }

    fn searched(&mut self, key: Key) -> Option<Key> {
        let Some(search) = &mut self.search else {
            if key != Key::Search {
                return Some(key);
            }
            self.search = Some(Search {
                looked_for: String::new(),
                found: None,
                before: (self.text.clone(), self.at),
            });
            return None;
        };
        let from = match key {
            Key::Char(c) => {
                search.looked_for.push(c);
                search.found.map(|found| found + 1)
            }
            Key::Backspace => {
                search.looked_for.pop();
                None
            }
            Key::Search => search.found,
            Key::Stop => {
                (self.text, self.at) = std::mem::take(&mut search.before);
                self.search = None;
                return None;
            }
            key => {
                self.recalled = search.found;
                self.draft = std::mem::take(&mut search.before.0);
                self.search = None;
                return Some(key);
            }
        };
        let entries = &self.editor.entries;
        let found = entries[..from.unwrap_or(entries.len())]
            .iter()
            .rposition(|entry| !search.looked_for.is_empty() && entry.contains(&search.looked_for));
        if let Some(found) = found {
            search.found = Some(found);
            let entry = &entries[found];
            let byte = entry.find(&search.looked_for).unwrap_or(0);
            self.at = entry[..byte].chars().count();
            self.text = entry.chars().collect();
        }
        None
    }

    fn typed(&mut self, c: char) {
        let start = self.line_start();
        let blank = self.text[start..self.at].iter().all(|c| *c == ' ');
        if ['}', ']', ')'].contains(&c) && blank && self.at - start >= INDENT.len() {
            self.at -= INDENT.len();
            self.text.drain(self.at..self.at + INDENT.len());
        }
        self.text.insert(self.at, c);
        self.at += 1;
    }

    fn insert(&mut self, more: &str) {
        let more: Vec<char> = more.chars().collect();
        self.at += more.len();
        let at = self.at - more.len();
        self.text.splice(at..at, more);
    }

    fn new_line(&mut self) {
        let before: String = self.text[..self.at].iter().collect();
        let depth = self.helper.open(&before);
        self.insert(&format!("\n{}", INDENT.repeat(depth)));
    }

    fn delete(&mut self) {
        if self.at < self.text.len() {
            self.text.remove(self.at);
        }
    }

    fn kill(&mut self, from: usize, to: usize) {
        if from < to {
            self.editor.killed = self.text.drain(from..to).collect();
            self.at = from;
        }
    }

    fn line_start(&self) -> usize {
        let before = self.text[..self.at].iter();
        before
            .clone()
            .rposition(|c| *c == '\n')
            .map_or(0, |at| at + 1)
    }

    fn line_end(&self) -> usize {
        let after = self.text[self.at..].iter().position(|c| *c == '\n');
        after.map_or(self.text.len(), |more| self.at + more)
    }

    fn word_left(&self) -> usize {
        let mut at = self.at;
        while at > 0 && !of_word(self.text[at - 1]) {
            at -= 1;
        }
        while at > 0 && of_word(self.text[at - 1]) {
            at -= 1;
        }
        at
    }

    fn word_right(&self) -> usize {
        let mut at = self.at;
        while at < self.text.len() && !of_word(self.text[at]) {
            at += 1;
        }
        while at < self.text.len() && of_word(self.text[at]) {
            at += 1;
        }
        at
    }

    fn up(&mut self) {
        let start = self.line_start();
        if start == 0 {
            let newest = self.recalled.unwrap_or(self.editor.entries.len());
            if newest > 0 {
                if self.recalled.is_none() {
                    self.draft = self.text.clone();
                }
                self.recall(Some(newest - 1));
            }
            return;
        }
        let column = self.at - start;
        self.at = start - 1;
        self.at = (self.line_start() + column).min(self.at);
    }

    fn down(&mut self) {
        let end = self.line_end();
        if end == self.text.len() {
            if let Some(at) = self.recalled {
                self.recall(Some(at + 1).filter(|at| *at < self.editor.entries.len()));
            }
            return;
        }
        let column = self.at - self.line_start();
        self.at = end + 1;
        self.at = (self.at + column).min(self.line_end());
    }

    fn recall(&mut self, entry: Option<usize>) {
        self.recalled = entry;
        self.text = match entry {
            Some(at) => self.editor.entries[at].chars().collect(),
            None => std::mem::take(&mut self.draft),
        };
        self.at = self.text.len();
    }

    fn complete(&mut self, out: &mut impl Write) -> io::Result<()> {
        if self.text[self.line_start()..self.at]
            .iter()
            .all(|c| *c == ' ')
        {
            self.insert(INDENT);
            return Ok(());
        }
        let before: String = self.text[..self.at].iter().collect();
        let (typed, found) = self.helper.complete(&before);
        let Some(first) = found.first() else {
            return Ok(());
        };
        let shared = found.iter().fold(first.chars().count(), |shared, other| {
            let same = first.chars().zip(other.chars()).take_while(|(a, b)| a == b);
            shared.min(same.count())
        });
        if shared > typed {
            let more: String = first.chars().take(shared).skip(typed).collect();
            self.insert(&more);
        } else if found.len() > 1 {
            let at = self.at;
            self.leave(out)?;
            self.at = at;
            out.write_all(table(&found, (self.size)().0).as_bytes())?;
        }
        Ok(())
    }

    fn draw(&mut self, out: &mut impl Write) -> io::Result<()> {
        let (columns, height) = (self.size)();
        let text: String = self.text.iter().collect();
        let first = self.search.as_ref().map_or_else(
            || self.prompts[0].to_string(),
            |search| format!("search '{}': ", search.looked_for),
        );
        let (rows, (row, column)) = laid_out(
            &self.text,
            self.at,
            [&first, self.prompts[1]],
            &self.helper.colours(&text),
            columns,
        );
        let top = (row + 1).saturating_sub(height);
        let shown = &rows[top..rows.len().min(top + height)];
        let mut drawn = String::new();
        if self.row > 0 {
            drawn.push_str(&format!("\x1b[{}A", self.row));
        }
        drawn.push_str("\r\x1b[J");
        drawn.push_str(&shown.join("\r\n"));
        let below = top + shown.len() - 1 - row;
        if below > 0 {
            drawn.push_str(&format!("\x1b[{below}A"));
        }
        drawn.push('\r');
        if column > 0 {
            drawn.push_str(&format!("\x1b[{column}C"));
        }
        self.row = row - top;
        out.write_all(drawn.as_bytes())?;
        out.flush()
    }
}

fn of_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn laid_out(
    text: &[char],
    at: usize,
    prompts: [&str; 2],
    colours: &[u8],
    columns: usize,
) -> (Vec<String>, (usize, usize)) {
    let mut rows = Vec::new();
    let mut row = prompts[0].to_string();
    let mut column = prompts[0].chars().map(width).sum::<usize>();
    let mut cursor = (0, 0);
    let mut colour = 0;
    for index in 0..=text.len() {
        let c = text.get(index).copied();
        let wide = c.filter(|c| *c != '\n').map_or(0, width);
        let full = column + wide > columns || (c.is_none() && column == columns);
        if full {
            row.push_str(if colour == 0 { "" } else { "\x1b[0m" });
            rows.push(std::mem::take(&mut row));
            (column, colour) = (0, 0);
        }
        if index == at {
            cursor = (rows.len(), column.min(columns - 1));
        }
        let wanted = match c {
            None | Some('\n') => 0,
            Some(_) => colours.get(index).copied().unwrap_or(0),
        };
        if wanted != colour {
            row.push_str(&format!("\x1b[{wanted}m"));
            colour = wanted;
        }
        match c {
            Some('\n') => {
                rows.push(std::mem::replace(&mut row, prompts[1].to_string()));
                column = prompts[1].chars().map(width).sum();
            }
            Some(c) => {
                row.push(c);
                column += wide;
            }
            None => {}
        }
    }
    rows.push(row);
    (rows, cursor)
}

fn width(c: char) -> usize {
    match u32::from(c) {
        0x0300..=0x036f
        | 0x0483..=0x0489
        | 0x0591..=0x05bd
        | 0x200b..=0x200f
        | 0x20d0..=0x20ff
        | 0xfe00..=0xfe0f
        | 0xfe20..=0xfe2f => 0,
        0x1100..=0x115f
        | 0x2e80..=0x303e
        | 0x3041..=0x4dbf
        | 0x4e00..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe6f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1f64f
        | 0x1f680..=0x1f6ff
        | 0x1f900..=0x1f9ff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

fn table(names: &[String], columns: usize) -> String {
    let shown = &names[..names.len().min(SHOWN)];
    let widest = shown.iter().map(|name| name.chars().count()).max();
    let cell = widest.unwrap_or(0) + 2;
    let across = (columns / cell).max(1);
    let mut out = String::new();
    for row in shown.chunks(across) {
        let cells: String = row.iter().map(|name| format!("{name:<cell$}")).collect();
        out.push_str(cells.trim_end());
        out.push_str("\r\n");
    }
    if names.len() > shown.len() {
        out.push_str(&format!("and {} more\r\n", names.len() - shown.len()));
    }
    out
}

#[cfg(test)]
mod tests;
