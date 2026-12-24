use super::{Block, Expr, Op, Parser, Role, Scope, Stmt};
use crate::error::Error;
use crate::lexer::Token;
use crate::ranges::{AFTER, EACH, END, KEY, RANGE, TURNS};

fn call(name: &str, args: Vec<Expr>) -> Expr {
    Expr::Call(Box::new(name_of(name)), args)
}

fn name_of(name: &str) -> Expr {
    Expr::Variable(name.to_string())
}

fn hold(line: usize, name: &str, value: Expr) -> (usize, Stmt) {
    (line, Stmt::Let(name.to_string(), None, value))
}

fn joined(left: Expr, op: Op, right: Expr) -> Expr {
    Expr::Binary(Box::new(left), op, Box::new(right))
}

fn range_args(expr: &Expr) -> Option<&[Expr]> {
    match expr {
        Expr::Call(callee, args) => {
            matches!(&**callee, Expr::Variable(name) if name == RANGE).then_some(args)
        }
        _ => None,
    }
}

impl Parser {
    pub(super) fn range(&mut self) -> Result<Expr, Error> {
        let start = self.coalesce()?;
        let Some(counts) = self.range_sign() else {
            return Ok(start);
        };
        let end = self.operand(Self::coalesce)?;
        let mut args = vec![start, end, Expr::Bool(counts)];
        if self.at_by() {
            self.pos += 1;
            args.push(self.operand(Self::coalesce)?);
        }
        Ok(call(RANGE, args))
    }

    fn range_sign(&mut self) -> Option<bool> {
        let counts = match self.peek() {
            Some(Token::DotDot) => false,
            Some(Token::DotDotEqual) => true,
            _ => return None,
        };
        self.pos += 1;
        Some(counts)
    }

    fn at_by(&self) -> bool {
        matches!(self.peek(), Some(Token::Ident(word)) if word == "by")
    }

    pub(super) fn index(&mut self, target: Expr) -> Result<Expr, Error> {
        let outer = std::mem::replace(&mut self.no_struct, false);
        let index = self.nested(Self::index_inner);
        self.no_struct = outer;
        let index = index?;
        self.expect(Token::RightBracket)?;
        let Some([start, end, Expr::Bool(counts)]) = range_args(&index) else {
            return Ok(Expr::Index(Box::new(target), Box::new(index)));
        };
        let end = match end {
            end if !counts => end.clone(),
            Expr::Number(n) if *n >= 0.0 => Expr::Number(n + 1.0),
            end => call(AFTER, vec![end.clone()]),
        };
        let slice = Expr::Field(Box::new(target), "slice".to_string(), 0);
        Ok(Expr::Call(Box::new(slice), vec![start.clone(), end]))
    }

    fn index_inner(&mut self) -> Result<Expr, Error> {
        let line = self.next_line();
        let start = match self.peek() {
            Some(Token::DotDot | Token::DotDotEqual) => Expr::Number(0.0),
            _ => self.coalesce()?,
        };
        let Some(counts) = self.range_sign() else {
            return self.piped(line, start);
        };
        let end = if !counts && self.peek() == Some(&Token::RightBracket) {
            Expr::Number(END)
        } else {
            self.operand(Self::coalesce)?
        };
        Ok(call(RANGE, vec![start, end, Expr::Bool(counts)]))
    }

    pub(super) fn for_statement(&mut self) -> Result<Stmt, Error> {
        let line = self.opened();
        let first = self.identifier()?;
        let mut named = vec![self.pos];
        let mut second = None;
        if self.peek() == Some(&Token::Comma) {
            self.pos += 1;
            let name = self.identifier()?;
            if name == first && name != "_" {
                return Err(self.error(format!("'{name}' is listed twice")));
            }
            named.push(self.pos);
            second = Some(name);
        }
        self.expect(Token::In)?;
        let items = self.restricted_expression()?;
        let body = self.inside(Scope::Loop, |parser| {
            let body = parser.pos;
            for at in named {
                parser.pos = at;
                parser.mention(Role::Let);
            }
            parser.pos = body;
            parser.loop_body()
        })?;
        Ok(match second {
            Some(second) => paired(line, first, second, items, body),
            None => match range_args(&items) {
                Some([start, end, counts, by]) => stepped(
                    line,
                    first,
                    [start.clone(), end.clone(), counts.clone(), by.clone()],
                    body,
                ),
                _ => Stmt::For(first, items, body),
            },
        })
    }
}

fn paired(line: usize, key: String, value: String, items: Expr, mut body: Block) -> Stmt {
    let turn = || name_of("turn#");
    let from = call(KEY, vec![name_of("items#"), turn()]);
    let next = joined(turn(), Op::Add, Expr::Number(1.0));
    let mut turns = vec![
        (line, Stmt::Let(key, None, from)),
        (line, Stmt::Assign("turn#".to_string(), next)),
    ];
    turns.append(&mut body);
    let each = call(EACH, vec![name_of("items#")]);
    let block = vec![
        hold(line, "items#", items),
        hold(line, "turn#", Expr::Number(0.0)),
        (line, Stmt::For(value, each, turns)),
    ];
    Stmt::If(Expr::Bool(true), block, None)
}

fn stepped(line: usize, name: String, range: [Expr; 4], mut body: Block) -> Stmt {
    let [start, end, counts, by] = range;
    let mut block = vec![hold(line, "start#", start), hold(line, "end#", end)];
    let by = match by {
        Expr::Number(_) => by,
        Expr::Negate(inner) if matches!(*inner, Expr::Number(_)) => Expr::Negate(inner),
        by => {
            block.push(hold(line, "by#", by));
            name_of("by#")
        }
    };
    let args = vec![name_of("start#"), name_of("end#"), counts, by.clone()];
    block.push(hold(line, "count#", call(TURNS, args)));
    let gone = joined(name_of("turn#"), Op::Mul, by);
    let value = joined(name_of("start#"), Op::Add, gone);
    body.insert(0, (line, Stmt::Let(name, None, value)));
    let turns = vec![Expr::Number(0.0), name_of("count#"), Expr::Bool(false)];
    let each = Stmt::For("turn#".to_string(), call(RANGE, turns), body);
    block.push((line, each));
    Stmt::If(Expr::Bool(true), block, None)
}
