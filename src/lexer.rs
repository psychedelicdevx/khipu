use crate::error::Error;
use crate::parser::{MAX_NESTING, too_deep};

#[derive(Debug, Clone, PartialEq)]
pub enum StringPart {
    Text(String),
    Code(String),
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
    From,
    Struct,
    Enum,
    Match,
    FatArrow,
    True,
    False,
    NoneKeyword,
    Equals,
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
            Token::From => "from",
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
            Token::Pipe => "|>",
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
    scan_with(source, false)
}

fn scan_with(source: &str, hidden: bool) -> Result<(Tokens, Vec<Span>), Error> {
    scan_tokens(source, hidden).map_err(|error| error.found_by(crate::error::Stage::Syntax))
}

fn scan_tokens(source: &str, hidden: bool) -> Result<(Tokens, Vec<Span>), Error> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut spans = Vec::new();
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
            ('|', Some('>')) => Some(Token::Pipe),
            ('?', Some('?')) => Some(Token::QuestionQuestion),
            ('?', Some('.')) => Some(Token::QuestionDot),
            ('-', Some('>')) => Some(Token::Arrow),
            _ => None,
        };
        if let Some(token) = double {
            tokens.push((token, line));
            pos += 2;
            continue;
        }
        if c == '.' && next == Some('.') {
            let counts = chars.get(pos + 2) == Some(&'=');
            let token = if counts {
                Token::DotDotEqual
            } else {
                Token::DotDot
            };
            tokens.push((token, line));
            pos += if counts { 3 } else { 2 };
            continue;
        }

        let single = match c {
            '+' => Some(Token::Plus),
            '-' => Some(Token::Minus),
            '*' => Some(Token::Star),
            '/' => Some(Token::Slash),
            '%' => Some(Token::Percent),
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
            '"' => {
                let (token, end) = lex_string(&chars, pos, line, 0)?;
                tokens.push((token, line));
                pos = end;
            }
            c if c.is_ascii_digit() => {
                let start = pos;
                while pos < chars.len()
                    && (chars[pos].is_ascii_digit()
                        || chars[pos] == '.' && chars.get(pos + 1) != Some(&'.'))
                {
                    pos += 1;
                }
                let text: String = chars[start..pos].iter().collect();
                match text.parse::<f64>() {
                    Ok(value) => tokens.push((Token::Number(value), line)),
                    Err(_) => {
                        return Err(Error::new(line, format!("'{text}' is not a valid number")));
                    }
                }
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = pos;
                while pos < chars.len()
                    && (chars[pos].is_alphanumeric()
                        || chars[pos] == '_'
                        || (hidden && chars[pos] == '#'))
                {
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
                    "from" => Token::From,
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

    Ok((tokens, spans))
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
    let unterminated = |what: &str| Error::new(line, format!("{what} is never closed"));
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut pos = start + 1;

    loop {
        match chars.get(pos) {
            None | Some('\n') => return Err(unterminated("string")),
            Some('"') => {
                pos += 1;
                break;
            }
            Some('\\') => {
                let escaped = match chars.get(pos + 1) {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('"') => '"',
                    Some('\\') => '\\',
                    Some('$') => '$',
                    Some(other) => {
                        return Err(Error::new(line, format!("unknown escape '\\{other}'")));
                    }
                    None => return Err(unterminated("string")),
                };
                text.push(escaped);
                pos += 2;
            }
            Some('$') if chars.get(pos + 1) == Some(&'{') => {
                parts.push(StringPart::Text(std::mem::take(&mut text)));
                pos += 2;
                let code_start = pos;
                let mut depth = 1;
                while depth > 0 {
                    match chars.get(pos) {
                        None | Some('\n') => return Err(unterminated("'${'")),
                        Some('{') => depth += 1,
                        Some('}') => depth -= 1,
                        Some('"') => {
                            pos = match lex_string(chars, pos, line, inside + 1) {
                                Ok((_, end)) => end,
                                Err(error) if error.message.ends_with("never closed") => {
                                    return Err(unterminated("'${'"));
                                }
                                Err(error) => return Err(error),
                            };
                            continue;
                        }
                        _ => {}
                    }
                    pos += 1;
                }
                parts.push(StringPart::Code(
                    chars[code_start..pos - 1].iter().collect(),
                ));
            }
            Some(&c) => {
                text.push(c);
                pos += 1;
            }
        }
    }

    if parts.is_empty() {
        Ok((Token::Str(text), pos))
    } else {
        parts.push(StringPart::Text(text));
        Ok((Token::Template(parts), pos))
    }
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
    fn lexes_strings_with_escapes() {
        assert_eq!(
            tokens(r#""say \"hi\"\n" "\${x}""#),
            vec![
                Token::Str("say \"hi\"\n".to_string()),
                Token::Str("${x}".to_string()),
            ]
        );
    }

    #[test]
    fn splits_interpolated_strings() {
        assert_eq!(
            tokens(r#""total: ${price + tax}!""#),
            vec![Token::Template(vec![
                StringPart::Text("total: ".to_string()),
                StringPart::Code("price + tax".to_string()),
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
                StringPart::Code("\"}\"".to_string()),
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
