use crate::regex::charset::{self, Set};

const DEEPEST: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    Start,
    End,
    LineStart,
    LineEnd,
    Word,
    NotWord,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Empty,
    Chars(Set),
    Look(Look),
    Group(usize, Box<Node>),
    Concat(Vec<Node>),
    Either(Vec<Node>),
    Repeat(Box<Repeat>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Repeat {
    pub node: Node,
    pub min: u32,
    pub max: Option<u32>,
    pub greedy: bool,
    pub may_be_empty: bool,
}

#[derive(Debug)]
pub struct Pattern {
    pub node: Node,
    pub names: Vec<Option<String>>,
}

#[derive(Debug, PartialEq)]
pub struct Wrong {
    pub at: usize,
    pub message: String,
}

type Parsed<T> = Result<T, Wrong>;

#[derive(Clone, Copy, Default)]
struct Flags {
    any_case: bool,
    lines: bool,
    dot_all: bool,
    spaced: bool,
}

struct Parser {
    chars: Vec<char>,
    at: usize,
    flags: Flags,
    names: Vec<Option<String>>,
    depth: usize,
}

pub fn parse(pattern: &str) -> Parsed<Pattern> {
    let mut parser = Parser {
        chars: pattern.chars().collect(),
        at: 0,
        flags: Flags::default(),
        names: vec![None],
        depth: 0,
    };
    let node = parser.either()?;
    if parser.at < parser.chars.len() {
        return parser.wrong(
            parser.at,
            "this ')' closes no group, write \\) for the character",
        );
    }
    Ok(Pattern {
        node,
        names: parser.names,
    })
}

impl Node {
    fn may_be_empty(&self) -> bool {
        match self {
            Node::Empty | Node::Look(_) => true,
            Node::Chars(_) => false,
            Node::Group(_, node) => node.may_be_empty(),
            Node::Concat(nodes) => nodes.iter().all(Node::may_be_empty),
            Node::Either(nodes) => nodes.iter().any(Node::may_be_empty),
            Node::Repeat(repeat) => repeat.min == 0 || repeat.may_be_empty,
        }
    }

    pub fn first_text(&self, text: &mut String) -> bool {
        match self {
            Node::Empty | Node::Look(_) => true,
            Node::Chars(set) => {
                text.extend(set.only());
                set.only().is_some()
            }
            Node::Group(_, node) => node.first_text(text),
            Node::Concat(nodes) => nodes.iter().all(|node| node.first_text(text)),
            Node::Repeat(repeat) if repeat.min > 0 => {
                repeat.node.first_text(text);
                false
            }
            Node::Either(nodes) => {
                let mut shared = String::new();
                nodes[0].first_text(&mut shared);
                for node in &nodes[1..] {
                    let mut other = String::new();
                    node.first_text(&mut other);
                    let pairs = shared.chars().zip(other.chars());
                    let same = pairs.take_while(|(a, b)| a == b);
                    shared = same.map(|(c, _)| c).collect();
                }
                text.push_str(&shared);
                false
            }
            Node::Repeat(_) => false,
        }
    }

    pub fn needed_text(&self) -> String {
        let mut runs = vec![String::new()];
        self.needed_runs(&mut runs);
        runs.into_iter().max_by_key(String::len).unwrap_or_default()
    }

    fn needed_runs(&self, runs: &mut Vec<String>) {
        match self {
            Node::Empty | Node::Look(_) => {}
            Node::Chars(set) => match (set.only(), runs.last_mut()) {
                (Some(c), Some(run)) => run.push(c),
                _ => runs.push(String::new()),
            },
            Node::Group(_, node) => node.needed_runs(runs),
            Node::Concat(nodes) => nodes.iter().for_each(|node| node.needed_runs(runs)),
            Node::Repeat(repeat) if repeat.min > 0 => {
                runs.push(String::new());
                repeat.node.needed_runs(runs);
                runs.push(String::new());
            }
            Node::Either(_) | Node::Repeat(_) => runs.push(String::new()),
        }
    }
}

impl Parser {
    fn wrong<T>(&self, at: usize, message: impl Into<String>) -> Parsed<T> {
        Err(Wrong {
            at,
            message: message.into(),
        })
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn eat(&mut self, wanted: &str) -> bool {
        let rest = &self.chars[self.at..];
        let found = wanted.chars().count() <= rest.len()
            && wanted.chars().zip(rest).all(|(wanted, c)| wanted == *c);
        if found {
            self.at += wanted.chars().count();
        }
        found
    }

    fn skip_spaces(&mut self) {
        while self.flags.spaced {
            match self.peek() {
                Some('#') => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                Some(c) if c.is_whitespace() => self.at += 1,
                _ => break,
            }
        }
    }

    fn either(&mut self) -> Parsed<Node> {
        let mut nodes = vec![self.concat()?];
        while self.eat("|") {
            nodes.push(self.concat()?);
        }
        Ok(match nodes.len() {
            1 => nodes.remove(0),
            _ => Node::Either(nodes),
        })
    }

    fn concat(&mut self) -> Parsed<Node> {
        let mut nodes = Vec::new();
        loop {
            self.skip_spaces();
            let start = self.at;
            let Some(c) = self.peek() else { break };
            let node = match c {
                '|' | ')' => break,
                '*' | '+' | '?' => {
                    return self.wrong(
                        start,
                        format!("there is nothing to repeat before this '{c}', write \\{c} for the character"),
                    );
                }
                '(' => match self.group()? {
                    Some(node) => node,
                    None => continue,
                },
                '[' => Node::Chars(self.class()?),
                '\\' => self.escape()?,
                _ => {
                    self.at += 1;
                    match c {
                        '.' if self.flags.dot_all => Node::Chars(Set::default().negated()),
                        '.' => Node::Chars(Set::one('\n').negated()),
                        '^' if self.flags.lines => Node::Look(Look::LineStart),
                        '^' => Node::Look(Look::Start),
                        '$' if self.flags.lines => Node::Look(Look::LineEnd),
                        '$' => Node::Look(Look::End),
                        _ => Node::Chars(self.cased(Set::one(c))),
                    }
                }
            };
            nodes.push(self.repeated(node)?);
        }
        Ok(match nodes.len() {
            0 => Node::Empty,
            1 => nodes.remove(0),
            _ => Node::Concat(nodes),
        })
    }

    fn cased(&self, set: Set) -> Set {
        if self.flags.any_case {
            set.any_case()
        } else {
            set
        }
    }

    fn repeated(&mut self, node: Node) -> Parsed<Node> {
        self.skip_spaces();
        let start = self.at;
        let Some((min, max)) = self.count()? else {
            return Ok(node);
        };
        if let Node::Look(_) = node
            && self.chars[start - 1] != ')'
        {
            return self.wrong(
                start,
                "a place in the text such as ^ or \\b cannot be repeated",
            );
        }
        let greedy = !self.eat("?");
        if self.peek() == Some('+') {
            return self.wrong(
                self.at,
                "a repeat that never gives back, such as a*+, is not supported",
            );
        }
        self.skip_spaces();
        let again = self.at;
        if self.count()?.is_some() {
            return self.wrong(
                again,
                "this repeats a repeat, put the first one in a group: (?:...)",
            );
        }
        Ok(Node::Repeat(Box::new(Repeat {
            may_be_empty: node.may_be_empty(),
            node,
            min,
            max,
            greedy,
        })))
    }

    fn count(&mut self) -> Parsed<Option<(u32, Option<u32>)>> {
        for (sign, count) in [("*", (0, None)), ("+", (1, None)), ("?", (0, Some(1)))] {
            if self.eat(sign) {
                return Ok(Some(count));
            }
        }
        let start = self.at;
        if !self.eat("{") {
            return Ok(None);
        }
        let min = self.number();
        let max = if self.eat(",") { self.number() } else { min };
        if !self.eat("}") || (min.is_none() && max.is_none()) {
            self.at = start;
            return Ok(None);
        }
        let low = min.unwrap_or(0);
        if max.is_some_and(|max| max < low) {
            return self.wrong(
                start,
                format!(
                    "the least count {low} is more than the most, {}",
                    max.unwrap_or(0)
                ),
            );
        }
        Ok(Some((low, max)))
    }

    fn number(&mut self) -> Option<u32> {
        let mut number = None;
        while let Some(digit) = self.peek().and_then(|c| c.to_digit(10)) {
            number = Some(
                number
                    .unwrap_or(0_u32)
                    .saturating_mul(10)
                    .saturating_add(digit),
            );
            self.at += 1;
        }
        number
    }

    fn group(&mut self) -> Parsed<Option<Node>> {
        let start = self.at;
        self.at += 1;
        let before = self.flags;
        let mut index = None;
        if self.eat("?") {
            for (sign, what) in [
                ("=", "looking ahead with (?=...)"),
                ("!", "looking ahead with (?!...)"),
                ("<=", "looking behind with (?<=...)"),
                ("<!", "looking behind with (?<!...)"),
            ] {
                if self.eat(sign) {
                    return self.wrong(
                        start,
                        format!("{what} is not supported, since it can take time that grows without bound"),
                    );
                }
            }
            if self.eat(">") {
                return self.wrong(
                    start,
                    "a group that never gives back, (?>...), is not supported",
                );
            }
            if self.eat("P<") || self.eat("<") {
                index = Some(self.name()?);
            } else if self.set_flags(start)? {
                return Ok(None);
            }
        } else {
            index = Some(None);
        }
        let index = index.map(|name| {
            self.names.push(name);
            self.names.len() - 1
        });
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.wrong(start, format!("groups are nested more than {DEEPEST} deep"));
        }
        let node = self.either()?;
        self.depth -= 1;
        if !self.eat(")") {
            return self.wrong(
                start,
                "this '(' is never closed, write \\( for the character",
            );
        }
        self.flags = before;
        Ok(Some(match index {
            Some(index) => Node::Group(index, Box::new(node)),
            None => node,
        }))
    }

    fn name(&mut self) -> Parsed<Option<String>> {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            self.at += 1;
        }
        let name: String = self.chars[start..self.at].iter().collect();
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) || !self.eat(">") {
            return self.wrong(
                start,
                "a group's name is made of a-z, A-Z, 0-9 and _, does not start with a digit and ends with '>'",
            );
        }
        if self.names.iter().flatten().any(|known| *known == name) {
            return self.wrong(start, format!("two groups are named '{name}'"));
        }
        Ok(Some(name))
    }

    fn set_flags(&mut self, start: usize) -> Parsed<bool> {
        let mut on = true;
        loop {
            let at = self.at;
            self.at += 1;
            let flag = match self.chars.get(at) {
                Some(':') => return Ok(false),
                Some(')') if at > start + 2 => return Ok(true),
                Some('-') if on => {
                    on = false;
                    continue;
                }
                Some('i') => &mut self.flags.any_case,
                Some('m') => &mut self.flags.lines,
                Some('s') => &mut self.flags.dot_all,
                Some('x') => &mut self.flags.spaced,
                _ => {
                    return self.wrong(
                        start,
                        "after '(?' comes one of the flags i, m, s and x, a ':' or a name as in (?<year>...)",
                    );
                }
            };
            *flag = on;
        }
    }

    fn escape(&mut self) -> Parsed<Node> {
        let start = self.at;
        let look = match self.chars.get(start + 1) {
            Some('b') => Look::Word,
            Some('B') => Look::NotWord,
            Some('A') => Look::Start,
            Some('z') => Look::End,
            Some('Z') => {
                return self.wrong(
                    start,
                    "\\Z is not supported, write \\z for the end of the text",
                );
            }
            Some('1'..='9' | 'k' | 'g') => {
                return self.wrong(
                    start,
                    "a group cannot be matched again later in the pattern, since that can take time that grows without bound",
                );
            }
            _ => return Ok(Node::Chars(self.escaped()?)),
        };
        self.at += 2;
        Ok(Node::Look(look))
    }

    fn escaped(&mut self) -> Parsed<Set> {
        let start = self.at;
        self.at += 2;
        let Some(&c) = self.chars.get(start + 1) else {
            return self.wrong(
                start,
                "a \\ needs a character after it, write \\\\ for the character",
            );
        };
        let class = match c {
            'd' | 'D' => Some(charset::digits()),
            'w' | 'W' => Some(charset::words()),
            's' | 'S' => Some(charset::spaces()),
            _ => None,
        };
        if let Some(class) = class {
            return Ok(if c.is_ascii_uppercase() {
                class.negated()
            } else {
                class
            });
        }
        let one = match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'f' => '\x0c',
            'v' => '\x0b',
            '0' => '\0',
            'x' => self.hex(start, 2)?,
            'u' => self.hex(start, 4)?,
            'p' | 'P' => {
                return self.wrong(
                    start,
                    "\\p is not supported, write \\w for letters and digits or a range such as [α-ω]",
                );
            }
            c if c.is_ascii_alphanumeric() => {
                return self.wrong(start, format!("unknown escape '\\{c}'"));
            }
            c => c,
        };
        Ok(self.cased(Set::one(one)))
    }

    fn hex(&mut self, start: usize, digits: usize) -> Parsed<char> {
        let from = self.at;
        let braces = self.eat("{");
        let first = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_hexdigit())
            && (braces || self.at < from + digits)
        {
            self.at += 1;
        }
        let text: String = self.chars[first..self.at].iter().collect();
        let whole = if braces {
            self.eat("}")
        } else {
            text.len() == digits
        };
        let found = u32::from_str_radix(&text, 16).ok().and_then(char::from_u32);
        match found.filter(|_| whole) {
            Some(c) => Ok(c),
            None => self.wrong(
                start,
                "a character by its number is written \\x41, \\u0041 or \\u{1f600}",
            ),
        }
    }

    fn class(&mut self) -> Parsed<Set> {
        let start = self.at;
        self.at += 1;
        let negated = self.eat("^");
        let first = self.at;
        let mut sets = Vec::new();
        loop {
            let from = self.at;
            let Some(c) = self.peek() else {
                return self.wrong(
                    start,
                    "this '[' is never closed, write \\[ for the character",
                );
            };
            if c == ']' && from > first {
                self.at += 1;
                break;
            }
            let low = self.member()?;
            let ranged = self.peek() == Some('-')
                && self.chars.get(self.at + 1).is_some_and(|&next| next != ']');
            if !ranged {
                sets.push(low);
                continue;
            }
            self.at += 1;
            let high = self.member()?;
            match (low.only(), high.only()) {
                (Some(low), Some(high)) if low <= high => sets.push(Set::of(&[(low, high)])),
                (Some(low), Some(high)) => {
                    return self.wrong(from, format!("the range {low}-{high} runs backwards"));
                }
                _ => {
                    return self.wrong(
                        from,
                        "a range goes from one character to another, write \\- for the character",
                    );
                }
            }
        }
        let mut set = Set::joined(&sets);
        if self.flags.any_case {
            set = set.any_case();
        }
        Ok(if negated { set.negated() } else { set })
    }

    fn member(&mut self) -> Parsed<Set> {
        let start = self.at;
        if self.eat("[:") {
            let letters = self.chars[self.at..]
                .iter()
                .take_while(|c| c.is_ascii_lowercase());
            let end = self.at + letters.count();
            if end > self.at && self.chars[end..].starts_with(&[':', ']']) {
                return self.wrong(
                    start,
                    "names such as [:alpha:] are not supported, write a-zA-Z",
                );
            }
            self.at = start;
        }
        if self.peek() != Some('\\') {
            self.at += 1;
            return Ok(Set::one(self.chars[start]));
        }
        if self.eat("\\b") {
            return Ok(Set::one('\x08'));
        }
        let outside = std::mem::take(&mut self.flags.any_case);
        let set = self.escaped();
        self.flags.any_case = outside;
        set
    }
}
