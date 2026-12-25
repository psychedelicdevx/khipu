use crate::error::Error;
use crate::lexer::{Span, Token, scan_all};

const INDENT: &str = "    ";

pub fn format(source: &str) -> Result<String, Error> {
    let chars: Vec<char> = source.chars().collect();
    let (tokens, spans, comments) = scan_all(source)?;
    let tokens: Vec<Token> = tokens.into_iter().map(|(token, _)| token).collect();
    let mut comments = comments.as_slice();
    let mut lines: Vec<String> = Vec::new();
    let mut opened_at: Vec<usize> = Vec::new();
    let mut header: Option<usize> = None;

    let mut next = 0;
    while next < tokens.len() || !comments.is_empty() {
        let length = tokens[next..]
            .iter()
            .take_while(|token| **token != Token::Newline)
            .count();
        let end = next + length;
        let until = spans.get(end).map_or(chars.len(), |span| span.0);
        let (beside, later) =
            comments.split_at(comments.partition_point(|comment| comment.0 < until));
        comments = later;
        let (tokens, spans) = (&tokens[next..end], &spans[next..end]);
        next = end + 1;

        if tokens.is_empty() && beside.is_empty() {
            lines.push(String::new());
            continue;
        }

        let closing = tokens.iter().take_while(|token| closes(token)).count();
        let spaced_clause = header.is_some()
            && matches!(tokens.first(), Some(Token::Ident(word)) if is_clause(word) && word != "costs")
            && matches!(tokens.get(1), Some(Token::LeftParen | Token::LeftBracket));
        let clause = spaced_clause
            || matches!(tokens.first(), Some(Token::Ident(word)) if is_clause(word))
                && !matches!(
                    tokens.get(1),
                    None | Some(
                        Token::Equals
                            | Token::Update(_)
                            | Token::Dot
                            | Token::QuestionDot
                            | Token::LeftParen
                            | Token::LeftBracket
                    )
                );
        let level = match opened_at.len().checked_sub(closing.max(1)) {
            Some(at) => opened_at[at] + usize::from(closing == 0),
            None => 0,
        } + usize::from(clause || tokens.first() == Some(&Token::Into));
        let mut line = Line {
            chars: &chars,
            level,
            out: INDENT.repeat(level),
        };
        line.write(tokens, spans, beside, spaced_clause);
        lines.push(line.out);

        for (index, token) in tokens.iter().enumerate() {
            if matches!(token, Token::Fn) && matches!(tokens.get(index + 1), Some(Token::Ident(_)))
            {
                header = Some(opened_at.len());
            } else if matches!(token, Token::LeftBrace)
                && header == Some(opened_at.len())
                && (!clause || index == 0 || index + 1 == tokens.len())
            {
                header = None;
            }
            if opens(token) {
                opened_at.push(level);
            } else if closes(token) {
                opened_at.pop();
            }
        }
    }

    let mut out = String::new();
    let mut blank = false;
    for line in &lines {
        if line.is_empty() {
            blank = true;
            continue;
        }
        let after_open = out.trim_end().ends_with(['{', '[', '(']);
        let before_close = line.trim_start().starts_with(['}', ']', ')']);
        if blank && !out.is_empty() && !after_open && !before_close {
            out.push('\n');
        }
        blank = false;
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

fn is_clause(word: &str) -> bool {
    matches!(word, "uses" | "requires" | "ensures" | "costs" | "example")
}

fn opens(token: &Token) -> bool {
    matches!(
        token,
        Token::LeftBrace | Token::LeftBracket | Token::LeftParen
    )
}

fn closes(token: &Token) -> bool {
    matches!(
        token,
        Token::RightBrace | Token::RightBracket | Token::RightParen
    )
}

fn is_value_end(token: &Token) -> bool {
    matches!(
        token,
        Token::Number(_)
            | Token::Str(_)
            | Token::Template(_)
            | Token::Ident(_)
            | Token::True
            | Token::False
            | Token::NoneKeyword
            | Token::RightParen
            | Token::RightBracket
            | Token::RightBrace
            | Token::Question
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Plain,
    Unary,
    GenericOpen,
    GenericClose,
    Hole,
    Word,
}

fn roles(tokens: &[Token], spans: &[(usize, usize)]) -> Vec<Role> {
    let mut roles = vec![Role::Plain; tokens.len()];
    let mut generic = 0;
    for (index, token) in tokens.iter().enumerate() {
        let prev = index.checked_sub(1).map(|at| &tokens[at]);
        let tight = index > 0 && spans[index - 1].1 == spans[index].0;
        roles[index] = match token {
            Token::Ident(word) if word == "by" && prev.is_some_and(is_value_end) => Role::Word,
            Token::Minus
                if index
                    .checked_sub(1)
                    .is_some_and(|at| roles[at] == Role::Word) =>
            {
                Role::Unary
            }
            Token::Minus | Token::Bang if !prev.is_some_and(is_value_end) => Role::Unary,
            Token::Bang | Token::Tilde => Role::Unary,
            Token::Less if tight && matches!(prev, Some(Token::Ident(_))) => {
                generic += 1;
                Role::GenericOpen
            }
            Token::Greater if generic > 0 => {
                generic -= 1;
                Role::GenericClose
            }
            Token::ShiftRight if generic > 1 => {
                generic -= 2;
                Role::GenericClose
            }
            Token::Question
                if !prev.is_some_and(is_value_end)
                    && index.checked_sub(1).map(|at| roles[at]) != Some(Role::GenericClose)
                    || index == 1
                        && matches!(prev, Some(Token::Ident(word)) if is_clause(word)) =>
            {
                Role::Hole
            }
            _ => Role::Plain,
        };
    }
    roles
}

#[must_use]
pub fn tokens_text(tokens: &[Token]) -> String {
    let spans: Vec<(usize, usize)> = (0..tokens.len()).map(|at| (2 * at, 2 * at + 1)).collect();
    let roles = roles(tokens, &spans);
    let mut out = String::new();
    for (index, token) in tokens.iter().enumerate() {
        if index > 0 && spaced(&tokens[index - 1], roles[index - 1], token, roles[index]) {
            out.push(' ');
        }
        match token {
            Token::Ident(name) => out.push_str(name),
            Token::Number(n) => {
                let _ = crate::value::write_number(&mut out, *n);
            }
            Token::Str(text) => out.push_str(&format!("{text:?}")),
            Token::Template(parts) => {
                out.push('"');
                for part in parts {
                    match part {
                        crate::lexer::StringPart::Text(text) => out.push_str(text),
                        crate::lexer::StringPart::Code { text: code, .. } => {
                            out.push_str("${");
                            out.push_str(code);
                            out.push('}');
                        }
                    }
                }
                out.push('"');
            }
            Token::Newline => {}
            other => out.push_str(other.to_string().trim_matches('\'')),
        }
    }
    out
}

struct Line<'a> {
    chars: &'a [char],
    level: usize,
    out: String,
}

impl Line<'_> {
    fn write(&mut self, tokens: &[Token], spans: &[Span], comments: &[Span], spaced_clause: bool) {
        let roles = roles(tokens, spans);
        let mut comments = comments.iter().peekable();
        for (index, token) in tokens.iter().enumerate() {
            let (start, end) = spans[index];
            let mut gap = index > 0
                && (spaced(&tokens[index - 1], roles[index - 1], token, roles[index])
                    || index == 1 && spaced_clause);
            while let Some(&comment) = comments.next_if(|comment| comment.0 < start) {
                self.comment(comment);
                gap = !matches!(
                    token,
                    Token::RightParen | Token::RightBracket | Token::Comma
                );
            }
            if gap {
                self.out.push(' ');
            }
            if matches!(token, Token::Str(_) | Token::Template(_)) {
                self.text(&self.chars[start..end]);
            } else {
                self.out.extend(&self.chars[start..end]);
            }
        }
        for &comment in comments {
            self.comment(comment);
        }
    }

    fn comment(&mut self, (start, end): Span) {
        if !(self.out.trim_start().is_empty() || self.out.ends_with(['(', '['])) {
            self.out.push(' ');
        }
        let text: String = self.chars[start..end].iter().collect();
        if !text.contains('\n') {
            self.out.push_str(text.trim_end());
            return;
        }
        let was = self.chars[..start]
            .iter()
            .rev()
            .take_while(|&&c| c != '\n')
            .count();
        let now = self.out.chars().rev().take_while(|&c| c != '\n').count();
        for (row, line) in text.lines().enumerate() {
            let line = line.trim_end();
            if row == 0 {
                self.out.push_str(line);
                continue;
            }
            self.out.push('\n');
            let space = line.len() - line.trim_start_matches(' ').len();
            if !line.is_empty() {
                self.out
                    .push_str(&" ".repeat((space + now).saturating_sub(was)));
                self.out.push_str(&line[space..]);
            }
        }
    }

    fn text(&mut self, chars: &[char]) {
        let text: String = chars.iter().collect();
        let Some((first, rows)) = text.split_once('\n') else {
            self.out.push_str(&text);
            return;
        };
        self.out.push_str(first.trim_end());
        let last = rows.rsplit('\n').next().unwrap_or(rows);
        let margin = &last[..last.len() - last.trim_start_matches([' ', '\t']).len()];
        for row in rows.split('\n') {
            self.out.push('\n');
            let row = row.strip_suffix('\r').unwrap_or(row);
            if let Some(row) = row.strip_prefix(margin).filter(|row| !row.is_empty()) {
                self.out.push_str(&INDENT.repeat(self.level + 1));
                self.out.push_str(row);
            }
        }
    }
}

fn spaced(prev: &Token, prev_role: Role, next: &Token, next_role: Role) -> bool {
    use Token::{
        Colon, Comma, Dot, DotDot, DotDotEqual, Fn, Ident, LeftBrace, LeftBracket, LeftParen,
        Question, QuestionDot, RightBrace, RightBracket, RightParen, Str,
    };
    if matches!(prev_role, Role::Unary | Role::GenericOpen)
        || matches!(next_role, Role::GenericOpen | Role::GenericClose)
    {
        return false;
    }
    if matches!(
        next,
        RightParen | RightBracket | Comma | Colon | Dot | QuestionDot
    ) || matches!(next, Question) && next_role != Role::Hole
        || matches!(
            prev,
            LeftParen | LeftBracket | Dot | QuestionDot | DotDot | DotDotEqual
        )
        || matches!(next, DotDot | DotDotEqual) && !matches!(prev, Comma)
    {
        return false;
    }
    if prev_role == Role::Word {
        return true;
    }
    if matches!((prev, next), (LeftBrace, RightBrace)) {
        return false;
    }
    let callable = matches!(prev, Ident(_) | RightParen | RightBracket | Fn)
        || prev_role == Role::GenericClose;
    if matches!(next, LeftParen) && callable {
        return false;
    }
    let indexable = matches!(prev, Ident(_) | RightParen | RightBracket | Str(_));
    !(matches!(next, LeftBracket) && indexable)
}

#[cfg(test)]
mod tests {
    use super::format;

    fn same(source: &str) {
        assert_eq!(format(source).unwrap(), source);
    }

    #[test]
    fn spaces_operators_and_tightens_brackets() {
        assert_eq!(
            format("let  x=( 1+2 )*-3\nprint( x ,[1,2][ 0 ] )\n").unwrap(),
            "let x = (1 + 2) * -3\nprint(x, [1, 2][0])\n"
        );
    }

    #[test]
    fn spaces_updates_like_assignments() {
        assert_eq!(
            format("fn f()\n  uses none\n{\nn+=1\nxs[ 0 ]-=-2\np.x  *=3\n}\ncosts/=2\nuses %=2\n")
                .unwrap(),
            "fn f()\n    uses none\n{\n    n += 1\n    xs[0] -= -2\n    p.x *= 3\n}\ncosts /= 2\nuses %= 2\n"
        );
    }

    #[test]
    fn reindents_blocks_and_keeps_comments() {
        assert_eq!(
            format("fn f(a: number) -> number {\n// double it\n  return a*2 // done\n}\n").unwrap(),
            "fn f(a: number) -> number {\n    // double it\n    return a * 2 // done\n}\n"
        );
    }

    #[test]
    fn keeps_numbers_and_raw_text_as_they_are_written() {
        same("let n = 1_000 + 0xFF - 1e-9\nlet r = r\"\\d ${n}\"\n");
    }

    #[test]
    fn keeps_block_comments_where_they_are() {
        assert_eq!(
            format("/* a */let x=f(/* b */1,2/* c */)/* d */\nfn g(  )/* e */{ /* f */ }\n")
                .unwrap(),
            "/* a */ let x = f(/* b */ 1, 2 /* c */) /* d */\nfn g() /* e */ { /* f */ }\n"
        );
        assert_eq!(
            format("fn f() {\n  /* one\n     two   \n\n  three\n */\n  g(1,/* a\n  b */2)\n}\n")
                .unwrap(),
            "fn f() {\n    /* one\n       two\n\n    three\n   */\n    g(1, /* a\n     b */ 2)\n}\n"
        );
        same("fn f()\n    requires /* why */ (true)\n{\n}\n");
    }

    #[test]
    fn text_over_several_lines_moves_with_its_code_and_stays_the_same_text() {
        let source = "fn f(){\nreturn g(\"\"\"  \n a {\n\n   ${ b }  \n \"\"\",1)\n}\n";
        let after = "fn f() {\n    return g(\"\"\"\n        a {\n\n          ${ b }  \n        \"\"\", 1)\n}\n";
        assert_eq!(format(source).unwrap(), after);
        same(after);
        let text = |source: &str| {
            crate::lexer::lex(source)
                .unwrap()
                .into_iter()
                .find_map(|(token, _)| match token {
                    crate::lexer::Token::Template(parts) => {
                        Some(format!("{parts:?}").replace(char::is_numeric, ""))
                    }
                    _ => None,
                })
        };
        assert_eq!(text(source), text(after));
    }

    #[test]
    fn spaces_bit_operators_and_tells_a_shift_from_closed_types() {
        assert_eq!(
            format("let a=x&1|~ y^-1<<2>>3\na<<=1\na>>=1\nlet b:list<list<number>> =[[1]]\nfn f(a: list<list<number>>) -> list<list<T>>? {\n}\n").unwrap(),
            "let a = x & 1 | ~y ^ -1 << 2 >> 3\na <<= 1\na >>= 1\nlet b: list<list<number>> = [[1]]\nfn f(a: list<list<number>>) -> list<list<T>>? {\n}\n"
        );
    }

    #[test]
    fn keeps_generics_types_and_records_tidy() {
        same("fn largest<T>(items: list<T>, score: fn(T) -> number) -> T? {\n    return none\n}\n");
        same(
            "struct Pair<A, B> {\n    a: A\n}\nenum Option<T> { Some(T), Nothing }\nlet p: Pair<number, Option<list<string>>?> = none\n",
        );
        same("let p = Point { x: 1, y: -2 }\nlet empty = {}\n");
        same("if !done && a < b {\n    print(\"${a} < ${b}\")\n}\n");
    }

    #[test]
    fn patterns_are_spaced_like_the_values_they_take() {
        assert_eq!(
            format("let {name,at:{x,y}}=p\nlet[a,_]=q\nfor[a,b]in pairs{\nif let Some( n )=a{\nprint(n)\n}\n}\nlet m=match v{\n-5 ..-1|1 ..= 9=>1\n[ first,.. rest ]if first>-1=>return\n[ .. ]=>-1\nPoint{x:0|1 , y}=>y\n{}=>0\n}\n").unwrap(),
            "let { name, at: { x, y } } = p\nlet [a, _] = q\nfor [a, b] in pairs {\n    if let Some(n) = a {\n        print(n)\n    }\n}\nlet m = match v {\n    -5..-1 | 1..=9 => 1\n    [first, ..rest] if first > -1 => return\n    [..] => -1\n    Point { x: 0 | 1, y } => y\n    {} => 0\n}\n"
        );
    }

    #[test]
    fn a_pipe_is_one_step_further_in() {
        let source = "let n = [3, 1]\n|>sorted(up:true)|>first\n      |> with(fn(x=1,y:number=2) {\nreturn x\n})\nprint(n)\n";
        let formatted = "let n = [3, 1]\n    |> sorted(up: true) |> first\n    |> with(fn(x = 1, y: number = 2) {\n        return x\n    })\nprint(n)\n";
        assert_eq!(format(source).unwrap(), formatted);
        assert_eq!(format(formatted).unwrap(), formatted);
    }

    #[test]
    fn a_hole_is_spaced_like_a_value_and_an_optional_type_is_not() {
        assert_eq!(
            format("fn f(a:string ?,b:list<T> ?)->T ?\nrequires  ?\n{\nlet x=?\nlet y=a>?&&f(?,[ ? ],{a:?})??  ?\nreturn  ?\n}\n").unwrap(),
            "fn f(a: string?, b: list<T>?) -> T?\n    requires ?\n{\n    let x = ?\n    let y = a > ? && f(?, [?], { a: ? }) ?? ?\n    return ?\n}\n"
        );
    }

    #[test]
    fn ranges_are_tight_and_their_step_is_a_word() {
        assert_eq!(
            format("for i in 0 .. 10 by  2{\n}\nfor i in 10 ..= -1 by-1 {\n}\nlet r=(0)..n+1 by(2)\nxs[ 1 .. ]\nxs[ ..=2 ]\nlet by = 1 - by - 1\nfor i , x in xs {\n}\n").unwrap(),
            "for i in 0..10 by 2 {\n}\nfor i in 10..=-1 by -1 {\n}\nlet r = (0)..n + 1 by (2)\nxs[1..]\nxs[..=2]\nlet by = 1 - by - 1\nfor i, x in xs {\n}\n"
        );
    }

    #[test]
    fn maps_are_spaced_like_records_and_lists() {
        assert_eq!(
            format("let m:map<string , list<number>> =  [ \"a\" :[1] ,b:[ ] ]\nlet e=[ : ]\n")
                .unwrap(),
            "let m: map<string, list<number>> = [\"a\": [1], b: []]\nlet e = [:]\n"
        );
        same("let m = [\n    \"a\": 1,\n    \"b\": 2,\n]\n");
    }

    #[test]
    fn brackets_opened_on_one_line_indent_once() {
        same(
            "let made = map(xs, fn(x) {\n    return x\n}, 1)\norders.push(Order {\n    lines: [\n        1,\n    ],\n})\ng([{\n    a: 1,\n}, {\n    a: 2,\n}])\nh(\n    k(\n        1,\n    ),\n)\n",
        );
        same("fn f()\n    example sum([\n        1,\n    ]) == 1\n{\n}\n");
        assert_eq!(format("}\n)\nlet a = 1\n").unwrap(), "}\n)\nlet a = 1\n");
    }

    #[test]
    fn indents_contracts() {
        assert_eq!(
            format("fn half(n: number) -> number\n uses  File ,Http\nrequires n >= 0\n costs n*log( n )\n  example half(4) == 2\n{\nreturn n / 2\n}\nlet example = 1\ncosts(1)\ncosts = 2\n").unwrap(),
            "fn half(n: number) -> number\n    uses File, Http\n    requires n >= 0\n    costs n * log(n)\n    example half(4) == 2\n{\n    return n / 2\n}\nlet example = 1\ncosts(1)\ncosts = 2\n"
        );
    }

    #[test]
    fn a_clause_that_begins_with_a_bracket_is_not_a_call() {
        same(
            "fn half(n: number) -> number\n    requires (n ?? 0) > 0\n    ensures (result) < n\n    example (half(4)) == 2\n{\n    requires(n)\n    return n / 2\n}\nexample(1)\n",
        );
    }

    #[test]
    fn collapses_blank_lines() {
        assert_eq!(
            format("\n\nlet a = 1\n\n\n\nlet b = 2\n{\n\nlet c = 3\n\n}\n\n").unwrap(),
            "let a = 1\n\nlet b = 2\n{\n    let c = 3\n}\n"
        );
    }

    #[test]
    fn formatting_twice_changes_nothing() {
        for entry in std::fs::read_dir("examples").unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "kp") {
                let once = format(&std::fs::read_to_string(&path).unwrap()).unwrap();
                assert_eq!(format(&once).unwrap(), once, "{}", path.display());
            }
        }
    }
}
