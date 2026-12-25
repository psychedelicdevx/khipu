use crate::error::Error;
use crate::parser::{MAX_NESTING, Op, too_deep};

#[derive(Debug, Clone, PartialEq)]
pub enum StringPart {
    Text(String),
    Code { text: String, at: usize, row: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Number(f64),
    Str(String),
    Template(Vec<StringPart>),
    Ident(String),
    Let,
    Fn,
    Return,
    If,
    Else,
    While,
    For,
    In,
    Break,
    Continue,
    Import,
    Struct,
    Enum,
    Match,
    FatArrow,
    True,
    False,
    NoneKeyword,
    Equals,
    Update(Op),
    EqualEqual,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    AndAnd,
    OrOr,
    Pipe,
    QuestionQuestion,
    QuestionDot,
    Question,
    Arrow,
    Bang,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Ampersand,
    Into,
    Caret,
    Tilde,
    ShiftLeft,
    ShiftRight,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Comma,
    Colon,
    Dot,
    DotDot,
    DotDotEqual,
    Newline,
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let symbol = match self {
            Token::Number(value) => return write!(f, "'{value}'"),
            Token::Str(_) | Token::Template(_) => return write!(f, "string"),
            Token::Ident(name) => return write!(f, "'{name}'"),
            Token::Newline => return write!(f, "end of line"),
            Token::Update(op) => return write!(f, "'{}='", crate::value::symbol(*op)),
            Token::Let => "let",
            Token::Fn => "fn",
            Token::Return => "return",
            Token::If => "if",
            Token::Else => "else",
            Token::While => "while",
            Token::For => "for",
            Token::In => "in",
            Token::Break => "break",
            Token::Continue => "continue",
            Token::Import => "import",
            Token::Struct => "struct",
            Token::Enum => "enum",
            Token::Match => "match",
            Token::FatArrow => "=>",
            Token::True => "true",
            Token::False => "false",
            Token::NoneKeyword => "none",
            Token::Equals => "=",
            Token::EqualEqual => "==",
            Token::BangEqual => "!=",
            Token::Less => "<",
            Token::LessEqual => "<=",
            Token::Greater => ">",
            Token::GreaterEqual => ">=",
            Token::AndAnd => "&&",
            Token::OrOr => "||",
            Token::Pipe => "|",
            Token::Into => "|>",
            Token::QuestionQuestion => "??",
            Token::QuestionDot => "?.",
            Token::Question => "?",
            Token::Arrow => "->",
            Token::Bang => "!",
            Token::Plus => "+",
            Token::Minus => "-",
            Token::Star => "*",
            Token::Slash => "/",
            Token::Percent => "%",
            Token::Ampersand => "&",
            Token::Caret => "^",
            Token::Tilde => "~",
            Token::ShiftLeft => "<<",
            Token::ShiftRight => ">>",
            Token::LeftParen => "(",
            Token::RightParen => ")",
            Token::LeftBrace => "{",
            Token::RightBrace => "}",
            Token::LeftBracket => "[",
            Token::RightBracket => "]",
            Token::Comma => ",",
            Token::Colon => ":",
            Token::Dot => ".",
            Token::DotDot => "..",
            Token::DotDotEqual => "..=",
        };
        write!(f, "'{symbol}'")
    }
}

pub type Span = (usize, usize);
pub type Tokens = Vec<(Token, usize)>;

pub fn lex(source: &str) -> Result<Tokens, Error> {
    Ok(scan(source)?.0)
}

pub fn lex_prelude(source: &str) -> Result<Tokens, Error> {
    Ok(scan_with(source, true)?.0)
}

pub fn scan(source: &str) -> Result<(Tokens, Vec<Span>), Error> {
    let (tokens, spans, _) = scan_all(source)?;
    Ok((tokens, spans))
}

pub fn scan_all(source: &str) -> Result<(Tokens, Vec<Span>, Vec<Span>), Error> {
    scan_with(source, false)
}

fn scan_with(source: &str, hidden: bool) -> Result<(Tokens, Vec<Span>, Vec<Span>), Error> {
    scan_tokens(source, hidden).map_err(|error| error.found_by(crate::error::Stage::Syntax))
}

fn scan_tokens(source: &str, hidden: bool) -> Result<(Tokens, Vec<Span>, Vec<Span>), Error> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut spans = Vec::new();
    let mut comments = Vec::new();
    let mut pos = 0;
    let mut line = 1;
    let mut start = 0;

    while pos < chars.len() {
        if tokens.len() > spans.len() {
            spans.push((start, pos));
        }
        start = pos;
        let c = chars[pos];
        let next = chars.get(pos + 1).copied();

        if (c, next) == ('/', Some('/')) || pos == 0 && (c, next) == ('#', Some('!')) {
            while pos < chars.len() && chars[pos] != '\n' {
                pos += 1;
            }
            comments.push((start, pos));
            continue;
        }
        if c == '/' && next == Some('*') {
            pos = comment_end(&chars, start, line)?;
            line += newlines(&chars[start..pos]);
            comments.push((start, pos));
            continue;
        }

        if chars[pos..].starts_with(&['.', '.', '=']) {
            tokens.push((Token::DotDotEqual, line));
            pos += 3;
            continue;
        }

        let double = match (c, next) {
            ('=', Some('=')) => Some(Token::EqualEqual),
            ('=', Some('>')) => Some(Token::FatArrow),
            ('!', Some('=')) => Some(Token::BangEqual),
            ('<', Some('=')) => Some(Token::LessEqual),
            ('>', Some('=')) => Some(Token::GreaterEqual),
            ('&', Some('&')) => Some(Token::AndAnd),
            ('|', Some('|')) => Some(Token::OrOr),
            ('|', Some('>')) => Some(Token::Into),
            ('?', Some('?')) => Some(Token::QuestionQuestion),
            ('?', Some('.')) => Some(Token::QuestionDot),
            ('-', Some('>')) => Some(Token::Arrow),
            ('+', Some('=')) => Some(Token::Update(Op::Add)),
            ('-', Some('=')) => Some(Token::Update(Op::Sub)),
            ('*', Some('=')) => Some(Token::Update(Op::Mul)),
            ('/', Some('=')) => Some(Token::Update(Op::Div)),
            ('%', Some('=')) => Some(Token::Update(Op::Rem)),
            ('&', Some('=')) => Some(Token::Update(Op::BitAnd)),
            ('|', Some('=')) => Some(Token::Update(Op::BitOr)),
            ('^', Some('=')) => Some(Token::Update(Op::BitXor)),
            ('<', Some('<')) => Some(Token::ShiftLeft),
            ('>', Some('>')) => Some(Token::ShiftRight),
            ('.', Some('.')) => Some(Token::DotDot),
            _ => None,
        };
        if let Some(token) = double {
            pos += 2;
            let shift = match token {
                Token::ShiftLeft => Some(Op::ShiftLeft),
                Token::ShiftRight => Some(Op::ShiftRight),
                _ => None,
            };
            let update = shift.filter(|_| chars.get(pos) == Some(&'='));
            pos += usize::from(update.is_some());
            tokens.push((update.map_or(token, Token::Update), line));
            continue;
        }
        let single = match c {
            '+' => Some(Token::Plus),
            '-' => Some(Token::Minus),
            '*' => Some(Token::Star),
            '/' => Some(Token::Slash),
            '%' => Some(Token::Percent),
            '&' => Some(Token::Ampersand),
            '|' => Some(Token::Pipe),
            '^' => Some(Token::Caret),
            '~' => Some(Token::Tilde),
            '(' => Some(Token::LeftParen),
            ')' => Some(Token::RightParen),
            '{' => Some(Token::LeftBrace),
            '}' => Some(Token::RightBrace),
            '[' => Some(Token::LeftBracket),
            ']' => Some(Token::RightBracket),
            ',' => Some(Token::Comma),
            ':' => Some(Token::Colon),
            '.' => Some(Token::Dot),
            '=' => Some(Token::Equals),
            '<' => Some(Token::Less),
            '>' => Some(Token::Greater),
            '!' => Some(Token::Bang),
            '?' => Some(Token::Question),
            '\n' => Some(Token::Newline),
            _ => None,
        };
        if let Some(token) = single {
            tokens.push((token, line));
            if c == '\n' {
                line += 1;
            }
            pos += 1;
            continue;
        }

        match c {
            ' ' | '\t' | '\r' => pos += 1,
            '"' | 'r' if c == '"' || next == Some('"') => {
                let (token, end) = lex_string(&chars, pos, line, 0)?;
                tokens.push((token, line));
                line += newlines(&chars[pos..end]);
                pos = end;
            }
            c if c.is_ascii_digit() => {
                let text = number_text(&chars[pos..]);
                pos += text.chars().count();
                let value = read_number(&text).map_err(|message| Error::new(line, message))?;
                tokens.push((Token::Number(value), line));
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = pos;
                while pos < chars.len() && (is_name(chars[pos]) || (hidden && chars[pos] == '#')) {
                    pos += 1;
                }
                let word: String = chars[start..pos].iter().collect();
                let token = match word.as_str() {
                    "let" => Token::Let,
                    "fn" => Token::Fn,
                    "return" => Token::Return,
                    "if" => Token::If,
                    "else" => Token::Else,
                    "while" => Token::While,
                    "for" => Token::For,
                    "in" => Token::In,
                    "break" => Token::Break,
                    "continue" => Token::Continue,
                    "import" => Token::Import,
                    "struct" => Token::Struct,
                    "enum" => Token::Enum,
                    "match" => Token::Match,
                    "true" => Token::True,
                    "false" => Token::False,
                    "none" => Token::NoneKeyword,
                    _ => Token::Ident(word),
                };
                tokens.push((token, line));
            }
            '\'' => {
                return Err(Error::new(
                    line,
                    "unexpected character ''', a string is written with double quotes",
                ));
            }
            other => {
                return Err(Error::new(line, format!("unexpected character '{other}'")));
            }
        }
    }
    if tokens.len() > spans.len() {
        spans.push((start, pos));
    }

    Ok((tokens, spans, comments))
}

fn newlines(chars: &[char]) -> usize {
    chars.iter().filter(|&&c| c == '\n').count()
}

fn number_text(chars: &[char]) -> String {
    let radix = matches!(chars, ['0', 'x' | 'b' | 'o', ..]);
    let mut end = 0;
    while let Some(&c) = chars.get(end) {
        let sign = matches!(c, '+' | '-') && !radix && matches!(chars[end - 1], 'e' | 'E');
        let dot = c == '.' && chars.get(end + 1) != Some(&'.');
        if !(c.is_alphanumeric() || c == '_' || dot || sign) {
            break;
        }
        end += 1;
    }
    chars[..end].iter().collect()
}

fn read_number(text: &str) -> Result<f64, String> {
    let digits = text.replace('_', "");
    let radix = match text.get(..2) {
        Some("0x") => Some((16, "a hexadecimal")),
        Some("0o") => Some((8, "an octal")),
        Some("0b") => Some((2, "a binary")),
        _ => None,
    };
    let is_digit = |c: char| c.is_digit(radix.map_or(10, |(radix, _)| radix));
    let body = &text[if radix.is_some() { 2 } else { 0 }..];
    if let Some((_, kind)) = radix {
        if let Some(wrong) = body.chars().find(|&c| c != '_' && !is_digit(c)) {
            return Err(format!(
                "'{text}' is not a valid number, '{wrong}' is not {kind} digit"
            ));
        }
        if digits.len() == 2 {
            return Err(format!(
                "'{text}' is not a valid number, it needs a digit after '{}'",
                &text[..2]
            ));
        }
    }
    if !body
        .split('_')
        .zip(body.split('_').skip(1))
        .all(|(before, after)| before.ends_with(is_digit) && after.starts_with(is_digit))
    {
        return Err(format!(
            "'{text}' is not a valid number, '_' can only stand between two digits"
        ));
    }
    if let Some((radix, _)) = radix {
        return u128::from_str_radix(&digits[2..], radix)
            .map(|value| value as f64)
            .map_err(|_| format!("'{text}' is not a valid number, it is too large"));
    }
    if digits.ends_with(['e', 'E', '+', '-']) {
        return Err(format!(
            "'{text}' is not a valid number, it needs a digit at the end"
        ));
    }
    match digits.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(value),
        Ok(_) => Err(format!("'{text}' is not a valid number, it is too large")),
        Err(_) => match text.split_once(|c: char| c.is_alphabetic()) {
            Some((number, _)) if number.ends_with('.') => {
                let name = &text[number.len()..];
                let number = number.trim_end_matches('.');
                Err(format!(
                    "'{text}' is not a valid number, write ({number}).{name}"
                ))
            }
            _ => Err(format!("'{text}' is not a valid number")),
        },
    }
}

struct Row {
    part: usize,
    offset: usize,
    at: usize,
    line: usize,
}

fn lex_string(
    chars: &[char],
    start: usize,
    line: usize,
    inside: usize,
) -> Result<(Token, usize), Error> {
    if inside > MAX_NESTING {
        return Err(too_deep(line, MAX_NESTING));
    }
    let raw = chars[start] == 'r';
    let opened = start + usize::from(raw);
    let long = chars[opened..].starts_with(&['"'; 3]);
    let quotes = &chars[opened..opened + if long { 3 } else { 1 }];
    let mut pos = opened + quotes.len();
    let after = pos + blanks(&chars[pos..]);
    let rows_follow = long && starts_line_end(&chars[after..]);
    if rows_follow {
        pos = after;
    }
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut rows: Vec<Row> = Vec::new();

    loop {
        let here = line + rows.len();
        match chars.get(pos) {
            None => return Err(never_closed("string", line)),
            Some('\r') if rows_follow && chars.get(pos + 1) == Some(&'\n') => pos += 1,
            Some('\n') if rows_follow => {
                if !rows.is_empty() {
                    text.push('\n');
                }
                pos += 1;
                rows.push(Row {
                    part: parts.len(),
                    offset: text.len(),
                    at: pos,
                    line: here + 1,
                });
            }
            Some('\n') if long => {
                return Err(Error::new(
                    line,
                    "text over several lines starts on the line after \"\"\"",
                ));
            }
            Some('\n') => return Err(never_closed("string", line)),
            Some('"') if chars[pos..].starts_with(quotes) => {
                pos += quotes.len();
                break;
            }
            Some('\\')
                if !raw
                    && match chars.get(pos + 1) {
                        None => true,
                        next => !rows_follow && next == Some(&'\n'),
                    } =>
            {
                return Err(never_closed("string", line));
            }
            Some('\\') if !raw => {
                let (escaped, end) = lex_escape(chars, pos, here)?;
                text.push(escaped);
                pos = end;
            }
            Some('$') if !raw && chars.get(pos + 1) == Some(&'{') => {
                parts.push(StringPart::Text(std::mem::take(&mut text)));
                let code = pos + 2;
                pos = code_end(chars, code, here, inside)?;
                parts.push(StringPart::Code {
                    text: chars[code..pos - 1].iter().collect(),
                    at: code - start,
                    row: rows.len(),
                });
            }
            Some(&c) => {
                text.push(c);
                pos += 1;
            }
        }
    }

    if let Some(last) = rows.pop() {
        let margin = &chars[last.at..pos - quotes.len()];
        if blanks(margin) < margin.len() {
            return Err(Error::new(
                last.line,
                "the \"\"\" that ends text over several lines needs a line of its own",
            ));
        }
        text.truncate(last.offset.saturating_sub(1));
        parts.push(StringPart::Text(text));
        remove_margin(&mut parts, &rows, chars, margin)?;
    } else {
        parts.push(StringPart::Text(text));
    }
    let token = match parts.pop() {
        Some(StringPart::Text(text)) if parts.is_empty() => Token::Str(text),
        last => {
            parts.extend(last);
            Token::Template(parts)
        }
    };
    Ok((token, pos))
}

fn remove_margin(
    parts: &mut [StringPart],
    rows: &[Row],
    chars: &[char],
    margin: &[char],
) -> Result<(), Error> {
    let mut cuts = Vec::with_capacity(rows.len());
    for row in rows {
        let written = &chars[row.at..];
        let space = blanks(written);
        cuts.push(if written.starts_with(margin) {
            margin.len()
        } else if starts_line_end(&written[space..]) {
            space
        } else {
            return Err(Error::new(
                row.line,
                "this line should start with the same spaces or tabs as the closing \"\"\"",
            ));
        });
    }
    let mut cuts = rows.iter().zip(cuts).peekable();
    for (index, part) in parts.iter_mut().enumerate() {
        if let StringPart::Text(text) = part {
            let mut kept = String::with_capacity(text.len());
            let mut from = 0;
            while let Some((row, cut)) = cuts.next_if(|(row, _)| row.part == index) {
                kept.push_str(&text[from..row.offset]);
                from = row.offset + cut;
            }
            kept.push_str(&text[from..]);
            *text = kept;
        }
    }
    Ok(())
}

fn blanks(chars: &[char]) -> usize {
    chars.iter().take_while(|c| matches!(c, ' ' | '\t')).count()
}

fn starts_line_end(chars: &[char]) -> bool {
    matches!(chars, ['\n', ..] | ['\r', '\n', ..])
}

fn never_closed(what: &str, line: usize) -> Error {
    Error::new(line, format!("{what} is never closed"))
}

fn lex_escape(chars: &[char], at: usize, line: usize) -> Result<(char, usize), Error> {
    let escaped = match chars.get(at + 1) {
        Some('n') => '\n',
        Some('r') => '\r',
        Some('t') => '\t',
        Some('0') => '\0',
        Some('"') => '"',
        Some('\\') => '\\',
        Some('$') => '$',
        Some('u') => {
            let digits: String = chars[at + 2..]
                .iter()
                .skip(1)
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            let end = at + 3 + digits.len();
            if chars.get(at + 2) != Some(&'{') || chars.get(end) != Some(&'}') || digits.is_empty()
            {
                return Err(Error::new(
                    line,
                    "unknown escape '\\u', write it like \\u{1f600}",
                ));
            }
            return u32::from_str_radix(&digits, 16)
                .ok()
                .and_then(char::from_u32)
                .map(|c| (c, end + 1))
                .ok_or_else(|| Error::new(line, format!("'\\u{{{digits}}}' is not a character")));
        }
        Some(other) if *other != '\n' => {
            return Err(Error::new(line, format!("unknown escape '\\{other}'")));
        }
        _ => return Err(Error::new(line, "unknown escape '\\' at the end of a line")),
    };
    Ok((escaped, at + 2))
}

fn code_end(chars: &[char], start: usize, line: usize, inside: usize) -> Result<usize, Error> {
    let mut pos = start;
    let mut depth = 1;
    while depth > 0 {
        match chars.get(pos) {
            None | Some('\n') => return Err(never_closed("'${'", line)),
            Some('{') => depth += 1,
            Some('}') => depth -= 1,
            Some('"') => {
                let raw = chars[pos - 1] == 'r' && !is_name(chars[pos - 2]);
                let begin = pos - usize::from(raw);
                pos = match lex_string(chars, begin, line, inside + 1) {
                    Ok((_, end)) if !chars[pos..end].contains(&'\n') => end,
                    Err(error) if !error.message.ends_with("never closed") => return Err(error),
                    _ => return Err(never_closed("'${'", line)),
                };
                continue;
            }
            _ => {}
        }
        pos += 1;
    }
    Ok(pos)
}

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn comment_end(chars: &[char], start: usize, line: usize) -> Result<usize, Error> {
    let mut pos = start + 2;
    let mut depth = 1;
    while depth > 0 {
        match chars[pos.min(chars.len())..] {
            [] => return Err(never_closed("comment", line)),
            ['/', '*', ..] => depth += 1,
            ['*', '/', ..] => depth -= 1,
            _ => {
                pos += 1;
                continue;
            }
        }
        pos += 2;
    }
    Ok(pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(source: &str) -> Vec<Token> {
        lex(source)
            .unwrap()
            .into_iter()
            .map(|(token, _)| token)
            .collect()
    }

    #[test]
    fn lexes_simple_math() {
        assert_eq!(
            tokens("2 + 3.5"),
            vec![Token::Number(2.0), Token::Plus, Token::Number(3.5)]
        );
    }

    #[test]
    fn reads_every_way_to_write_a_number() {
        for (text, value) in [
            ("007", 7.0),
            ("1.", 1.0),
            ("1_000_000", 1e6),
            ("1_0.2_5", 10.25),
            ("0xff", 255.0),
            ("0xFF_ff", 65535.0),
            ("0b1010", 10.0),
            ("0o17", 15.0),
            ("1e3", 1000.0),
            ("2.5E+3", 2500.0),
            ("1e-9", 1e-9),
            ("0e5", 0.0),
            ("9007199254740993", 9_007_199_254_740_992.0),
            ("0x20000000000001", 9_007_199_254_740_992.0),
            ("0xffff_ffff_ffff_ffff_ffff", 2f64.powi(80)),
        ] {
            assert_eq!(tokens(text), [Token::Number(value)], "{text}");
        }
        assert_eq!(
            tokens("1e3-0xe-1"),
            [
                Token::Number(1000.0),
                Token::Minus,
                Token::Number(14.0),
                Token::Minus,
                Token::Number(1.0),
            ]
        );
    }

    #[test]
    fn says_what_is_wrong_with_a_number() {
        for (text, why) in [
            ("1__0", ", '_' can only stand between two digits"),
            ("1_", ", '_' can only stand between two digits"),
            ("1_.5", ", '_' can only stand between two digits"),
            ("1._5", ", '_' can only stand between two digits"),
            ("1e_5", ", '_' can only stand between two digits"),
            ("0x_ff", ", '_' can only stand between two digits"),
            ("0x", ", it needs a digit after '0x'"),
            ("0b_", ", it needs a digit after '0b'"),
            ("0b12", ", '2' is not a binary digit"),
            ("0o8", ", '8' is not an octal digit"),
            ("0xfg", ", 'g' is not a hexadecimal digit"),
            ("0x1.8", ", '.' is not a hexadecimal digit"),
            ("1e", ", it needs a digit at the end"),
            ("1e-", ", it needs a digit at the end"),
            ("1e999", ", it is too large"),
            (
                "0x1_0000_0000_0000_0000_0000_0000_0000_0000",
                ", it is too large",
            ),
            ("1.2.3", ""),
            ("5px", ""),
            ("0X1", ""),
            ("2.pow", ", write (2).pow"),
        ] {
            let error = lex(&format!("\n{text}")).unwrap_err();
            assert_eq!(
                error.message,
                format!("'{text}' is not a valid number{why}")
            );
            assert_eq!(error.line, 2);
        }
    }

    #[test]
    fn the_longest_operator_is_taken() {
        assert_eq!(
            tokens("a&&b&c||d|e^~f<<2>>1<=3 &= |= ^= <<= >>= >>"),
            [
                Token::Ident("a".to_string()),
                Token::AndAnd,
                Token::Ident("b".to_string()),
                Token::Ampersand,
                Token::Ident("c".to_string()),
                Token::OrOr,
                Token::Ident("d".to_string()),
                Token::Pipe,
                Token::Ident("e".to_string()),
                Token::Caret,
                Token::Tilde,
                Token::Ident("f".to_string()),
                Token::ShiftLeft,
                Token::Number(2.0),
                Token::ShiftRight,
                Token::Number(1.0),
                Token::LessEqual,
                Token::Number(3.0),
                Token::Update(Op::BitAnd),
                Token::Update(Op::BitOr),
                Token::Update(Op::BitXor),
                Token::Update(Op::ShiftLeft),
                Token::Update(Op::ShiftRight),
                Token::ShiftRight,
            ]
        );
    }

    #[test]
    fn lexes_keywords_and_names() {
        assert_eq!(
            tokens("let total_2 = x"),
            vec![
                Token::Let,
                Token::Ident("total_2".to_string()),
                Token::Equals,
                Token::Ident("x".to_string()),
            ]
        );
    }

    #[test]
    fn skips_comments_and_counts_lines() {
        let result = lex("// hello\nx // the x\ny").unwrap();
        assert_eq!(
            result,
            vec![
                (Token::Newline, 1),
                (Token::Ident("x".to_string()), 2),
                (Token::Newline, 2),
                (Token::Ident("y".to_string()), 3),
            ]
        );
    }

    #[test]
    fn lexes_two_character_operators() {
        assert_eq!(
            tokens("a <= b == !c && d != e || f >= g"),
            vec![
                Token::Ident("a".to_string()),
                Token::LessEqual,
                Token::Ident("b".to_string()),
                Token::EqualEqual,
                Token::Bang,
                Token::Ident("c".to_string()),
                Token::AndAnd,
                Token::Ident("d".to_string()),
                Token::BangEqual,
                Token::Ident("e".to_string()),
                Token::OrOr,
                Token::Ident("f".to_string()),
                Token::GreaterEqual,
                Token::Ident("g".to_string()),
            ]
        );
    }

    #[test]
    fn an_operator_with_an_equals_sign_is_one_token() {
        assert_eq!(
            tokens("a += -b /= c // d"),
            vec![
                Token::Ident("a".to_string()),
                Token::Update(Op::Add),
                Token::Minus,
                Token::Ident("b".to_string()),
                Token::Update(Op::Div),
                Token::Ident("c".to_string()),
            ]
        );
    }

    #[test]
    fn lexes_strings_with_escapes() {
        assert_eq!(
            tokens(r#""say \"hi\"\n" "\${x}""#),
            vec![
                Token::Str("say \"hi\"\n".to_string()),
                Token::Str("${x}".to_string()),
            ]
        );
    }

    fn failed(source: &str) -> (usize, String) {
        let error = lex(source).unwrap_err();
        (error.line, error.message)
    }

    #[test]
    fn an_escape_can_name_any_character() {
        assert_eq!(
            tokens(r#""\r\0\u{41}\u{1f600}\u{00e9}""#),
            [Token::Str("\r\0A\u{1f600}\u{e9}".to_string())]
        );
        for escape in ["\\u", "\\u41", "\\u{}", "\\u{4x}", "\\u{41"] {
            assert_eq!(
                failed(&format!("\n\"{escape}\"")),
                (
                    2,
                    "unknown escape '\\u', write it like \\u{1f600}".to_string()
                )
            );
        }
        for digits in ["d800", "110000", "fffffffff"] {
            assert_eq!(
                failed(&format!("\"\\u{{{digits}}}\"")),
                (1, format!("'\\u{{{digits}}}' is not a character"))
            );
        }
        assert_eq!(
            failed("\"\\\n\""),
            (1, "string is never closed".to_string())
        );
    }

    #[test]
    fn text_over_several_lines_loses_the_margin_of_its_last_line() {
        let text = |source: &str| match tokens(source).remove(0) {
            Token::Str(text) => text,
            other => panic!("expected a string, got {other:?}"),
        };
        assert_eq!(
            text("\"\"\"\n    a \"b\"\n\n      c\\n \n    \"\"\""),
            "a \"b\"\n\n  c\n "
        );
        assert_eq!(text("\"\"\"  \r\n\ta\r\n \r\n\tb\r\n\t\"\"\""), "a\n\nb");
        assert_eq!(text("\"\"\"\n\"\"\""), "");
        assert_eq!(text("\"\"\"\n\n\"\"\""), "");
        assert_eq!(text("\"\"\"\n\n\n\"\"\""), "\n");
        assert_eq!(text("\"\"\"say \"\"hi\"\" \"\"\""), "say \"\"hi\"\" ");
        assert_eq!(
            lex("\"\"\"\n  a\n  \"\"\"\nb").unwrap()[1..],
            [(Token::Newline, 3), (Token::Ident("b".to_string()), 4)]
        );
        assert_eq!(
            tokens("\"\"\"\n  a ${b}\n  ${c}\n  \"\"\""),
            [Token::Template(vec![
                StringPart::Text("a ".to_string()),
                StringPart::Code {
                    text: "b".to_string(),
                    at: 10,
                    row: 1,
                },
                StringPart::Text("\n".to_string()),
                StringPart::Code {
                    text: "c".to_string(),
                    at: 17,
                    row: 2,
                },
                StringPart::Text(String::new()),
            ])]
        );
    }

    #[test]
    fn says_what_is_wrong_with_text_over_several_lines() {
        assert_eq!(
            failed("\n\"\"\"a\nb\n\"\"\""),
            (
                2,
                "text over several lines starts on the line after \"\"\"".to_string()
            )
        );
        assert_eq!(
            failed("\"\"\"\n  a\n  b\"\"\""),
            (
                3,
                "the \"\"\" that ends text over several lines needs a line of its own".to_string()
            )
        );
        assert_eq!(
            failed("\"\"\"\n    a\n  b\n\tc\n    \"\"\""),
            (
                3,
                "this line should start with the same spaces or tabs as the closing \"\"\""
                    .to_string()
            )
        );
        assert_eq!(
            failed("\n\"\"\"\n a\n\"\""),
            (2, "string is never closed".to_string())
        );
        assert_eq!(
            failed("\"\"\"\n\\q\n\"\"\""),
            (2, "unknown escape '\\q'".to_string())
        );
        assert_eq!(
            failed("\"\"\"\na\\\n\"\"\""),
            (2, "unknown escape '\\' at the end of a line".to_string())
        );
        assert_eq!(
            failed("\"\"\"\na\\"),
            (1, "string is never closed".to_string())
        );
        assert_eq!(
            failed("\"\"\"\n${a\n}\n\"\"\""),
            (2, "'${' is never closed".to_string())
        );
        assert_eq!(
            failed("\"${\"\"\"\na\n\"\"\"}\""),
            (1, "'${' is never closed".to_string())
        );
    }

    #[test]
    fn raw_text_is_taken_as_it_is_written() {
        assert_eq!(
            tokens(r#"r"\d+${2}\" + r + for"#),
            [
                Token::Str(r"\d+${2}\".to_string()),
                Token::Plus,
                Token::Ident("r".to_string()),
                Token::Plus,
                Token::For,
            ]
        );
        assert_eq!(
            tokens("r\"\"\"\n  \\n \"\n  \"\"\""),
            [Token::Str("\\n \"".to_string())]
        );
        assert_eq!(
            tokens(r#""${f(r"\")}""#)[0],
            Token::Template(vec![
                StringPart::Text(String::new()),
                StringPart::Code {
                    text: r#"f(r"\")"#.to_string(),
                    at: 3,
                    row: 0,
                },
                StringPart::Text(String::new()),
            ])
        );
        assert_eq!(
            failed("r\"a\n\""),
            (1, "string is never closed".to_string())
        );
    }

    #[test]
    fn a_block_comment_can_hold_others_and_lines() {
        assert_eq!(
            lex("a /* b /* \"c */ \n // */ + 1 /**/\nd").unwrap(),
            [
                (Token::Ident("a".to_string()), 1),
                (Token::Plus, 2),
                (Token::Number(1.0), 2),
                (Token::Newline, 2),
                (Token::Ident("d".to_string()), 3),
            ]
        );
        for source in ["\n/* a", "\n/* /* */", "\n/*/"] {
            assert_eq!(failed(source), (2, "comment is never closed".to_string()));
        }
    }

    #[test]
    fn splits_interpolated_strings() {
        assert_eq!(
            tokens(r#""total: ${price + tax}!""#),
            vec![Token::Template(vec![
                StringPart::Text("total: ".to_string()),
                StringPart::Code {
                    text: "price + tax".to_string(),
                    at: 10,
                    row: 0,
                },
                StringPart::Text("!".to_string()),
            ])]
        );
    }

    #[test]
    fn skips_strings_inside_interpolation() {
        assert_eq!(
            tokens("\"${\"}\"}\"")[0],
            Token::Template(vec![
                StringPart::Text(String::new()),
                StringPart::Code {
                    text: "\"}\"".to_string(),
                    at: 3,
                    row: 0,
                },
                StringPart::Text(String::new()),
            ])
        );
        assert_eq!(
            lex("\"hello ${name\")").unwrap_err().message,
            "'${' is never closed"
        );
    }

    #[test]
    fn reports_unclosed_strings() {
        let error = lex("let a = 1\nlet b = \"oops").unwrap_err();
        assert_eq!(error.line, 2);
        assert_eq!(error.message, "string is never closed");
    }

    #[test]
    fn lexes_lists_and_loops() {
        assert_eq!(
            tokens("for x in [1, 2] { break }"),
            vec![
                Token::For,
                Token::Ident("x".to_string()),
                Token::In,
                Token::LeftBracket,
                Token::Number(1.0),
                Token::Comma,
                Token::Number(2.0),
                Token::RightBracket,
                Token::LeftBrace,
                Token::Break,
                Token::RightBrace,
            ]
        );
    }
}
