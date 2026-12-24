use crate::error::Error;
use crate::parser::{MAX_NESTING, Op, too_deep};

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
    Update(Op),
    EqualEqual,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    AndAnd,
    OrOr,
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

        if c == '/' && next == Some('/') {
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
            ('?', Some('?')) => Some(Token::QuestionQuestion),
            ('?', Some('.')) => Some(Token::QuestionDot),
            ('-', Some('>')) => Some(Token::Arrow),
            ('+', Some('=')) => Some(Token::Update(Op::Add)),
            ('-', Some('=')) => Some(Token::Update(Op::Sub)),
            ('*', Some('=')) => Some(Token::Update(Op::Mul)),
            ('/', Some('=')) => Some(Token::Update(Op::Div)),
            ('%', Some('=')) => Some(Token::Update(Op::Rem)),
            _ => None,
        };
        if let Some(token) = double {
            tokens.push((token, line));
            pos += 2;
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
                let text = number_text(&chars[pos..]);
                pos += text.chars().count();
                let value = read_number(&text).map_err(|message| Error::new(line, message))?;
                tokens.push((Token::Number(value), line));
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

fn number_text(chars: &[char]) -> String {
    let radix = matches!(chars, ['0', 'x' | 'b' | 'o', ..]);
    let mut end = 0;
    while let Some(&c) = chars.get(end) {
        let sign = matches!(c, '+' | '-') && !radix && matches!(chars[end - 1], 'e' | 'E');
        if !(c.is_alphanumeric() || matches!(c, '_' | '.') || sign) {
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
