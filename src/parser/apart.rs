use super::{
    Arm, ArmBody, Block, Error, Expr, Mention, Op, Parser, Pattern, Scope, Stmt, Token, Type,
};

pub enum Test {
    If(Expr),
    Let(Pattern, Box<Expr>, Vec<Mention>),
}

impl Test {
    pub fn choose(self, line: usize, then: Block, otherwise: Option<Block>) -> Stmt {
        let arm = |pattern, body| Arm {
            pattern,
            guard: None,
            body: ArmBody::Block(body),
            line,
        };
        match self {
            Test::If(condition) => Stmt::If(condition, then, otherwise),
            Test::Let(pattern, value, _) => {
                let otherwise = otherwise.unwrap_or_default();
                let arms = if matches!(pattern, Pattern::Bind(_) | Pattern::Wildcard) {
                    let nothing = Pattern::Or(vec![Pattern::Literal(Expr::None)]);
                    vec![arm(nothing, otherwise), arm(pattern, then)]
                } else {
                    let rest = Pattern::Bind("else#".to_string());
                    vec![arm(pattern, then), arm(rest, otherwise)]
                };
                Stmt::Expr(Expr::Match(value, arms))
            }
        }
    }

    pub fn repeat(self, line: usize, body: Block) -> Stmt {
        match self {
            Test::If(condition) => Stmt::While(condition, body),
            test => {
                let stop = vec![(line, Stmt::Break)];
                let turn = test.choose(line, body, Some(stop));
                Stmt::While(Expr::Bool(true), vec![(line, turn)])
            }
        }
    }
}

impl Parser {
    pub(super) fn takes_apart(&self, at: usize) -> bool {
        let next = |step: usize| self.tokens.get(at + step).map(|(token, _)| token);
        match next(0) {
            Some(Token::LeftBrace | Token::LeftBracket) => true,
            Some(Token::Ident(_)) => matches!(
                next(1),
                Some(Token::LeftBrace | Token::LeftParen | Token::Dot)
            ),
            _ => false,
        }
    }

    pub(super) fn test(&mut self) -> Result<Test, Error> {
        if self.peek() != Some(&Token::Let) {
            return Ok(Test::If(self.restricted_expression()?));
        }
        self.pos += 1;
        let noted = self.index.mentions.len();
        let pattern = self.pattern()?;
        let named = self.index.mentions.split_off(noted);
        self.expect(Token::Equals)?;
        let value = Box::new(self.restricted_expression()?);
        Ok(Test::Let(pattern, value, named))
    }

    pub(super) fn tested(
        &mut self,
        test: &mut Test,
        scope: Scope,
        read: impl FnOnce(&mut Self) -> Result<Block, Error>,
    ) -> Result<Block, Error> {
        self.inside(scope, |parser| {
            if let Test::Let(_, _, named) = test {
                parser.index.mentions.append(named);
            }
            read(parser)
        })
    }

    pub(super) fn let_apart(&mut self) -> Result<Stmt, Error> {
        let noted = self.index.mentions.len();
        let pattern = self.fitting_pattern()?;
        let named = self.index.mentions.split_off(noted);
        self.expect(Token::Equals)?;
        let value = self.expression()?;
        self.index.mentions.extend(named);
        let mut parts = Vec::new();
        self.apart(&pattern, value, &mut parts);
        let last = parts.pop();
        self.before = parts;
        Ok(last.expect("a pattern of fields or items has a part"))
    }

    pub(super) fn for_apart(&mut self) -> Result<Stmt, Error> {
        let noted = self.index.mentions.len();
        let pattern = self.fitting_pattern()?;
        let mut named = self.index.mentions.split_off(noted);
        self.expect(Token::In)?;
        let line = self.line;
        let hidden = format!("for#{}", self.pos);
        let iterable = self.restricted_expression()?;
        let mut parts = Vec::new();
        self.apart(&pattern, Expr::Variable(hidden.clone()), &mut parts);
        let own = self.inside(Scope::Loop, |parser| {
            parser.index.mentions.append(&mut named);
            parser.loop_body()
        })?;
        let mut body: Block = parts.into_iter().map(|stmt| (line, stmt)).collect();
        body.extend(own);
        Ok(Stmt::For(hidden, iterable, body))
    }

    fn fitting_pattern(&mut self) -> Result<Pattern, Error> {
        let pattern = self.pattern()?;
        if fits(&pattern) {
            return Ok(pattern);
        }
        Err(self.error(
            "only names, fields and items can be taken apart here, use 'if let' or match for a value that may not fit"
                .to_string(),
        ))
    }

    fn apart(&self, pattern: &Pattern, value: Expr, parts: &mut Vec<Stmt>) {
        let hidden = format!("let#{}#{}", self.pos, parts.len());
        let whole = || Box::new(Expr::Variable(hidden.clone()));
        match pattern {
            Pattern::Bind(name) => parts.push(Stmt::Let(name.clone(), None, value)),
            Pattern::Fields(owner, fields) => {
                let ty = owner.clone().map(|owner| Type::Named(owner, Vec::new()));
                parts.push(Stmt::Let(hidden.clone(), ty, value));
                for field in fields {
                    let value = Expr::Field(whole(), field.name.clone(), field.at);
                    self.apart(&field.pattern, value, parts);
                }
            }
            Pattern::List { first, rest, last } => {
                let number = |n: usize| Expr::Number(n as f64);
                let from_end = |n: usize| {
                    let len = Expr::Field(whole(), "len".to_string(), 0);
                    let len = Expr::Call(Box::new(len), Vec::new());
                    Expr::Binary(Box::new(len), Op::Sub, Box::new(number(n)))
                };
                let checked = Expr::Call(
                    Box::new(Expr::Variable("items#".to_string())),
                    vec![
                        value,
                        number(first.len() + last.len()),
                        Expr::Bool(rest.is_some()),
                    ],
                );
                parts.push(Stmt::Let(hidden.clone(), None, checked));
                let item = |at: Expr| Expr::Index(whole(), Box::new(at));
                for (at, pattern) in first.iter().enumerate() {
                    self.apart(pattern, item(number(at)), parts);
                }
                if let Some(rest) = rest {
                    let slice = Expr::Field(whole(), "slice".to_string(), 0);
                    let bounds = vec![number(first.len()), from_end(last.len())];
                    self.apart(rest, Expr::Call(Box::new(slice), bounds), parts);
                }
                for (at, pattern) in last.iter().enumerate() {
                    self.apart(pattern, item(from_end(last.len() - at)), parts);
                }
            }
            _ => {}
        }
    }
}

fn fits(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Bind(_) | Pattern::Wildcard => true,
        Pattern::Fields(..) | Pattern::List { .. } => pattern.parts().into_iter().all(fits),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
