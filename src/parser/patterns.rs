use std::collections::HashSet;

use super::{Error, Expr, Parser, Pattern, Role, Token};

impl Pattern {
    #[must_use]
    pub fn parts(&self) -> Vec<&Pattern> {
        match self {
            Pattern::Wildcard | Pattern::Bind(_) | Pattern::Literal(_) => Vec::new(),
            Pattern::Variant { inner, .. } | Pattern::Or(inner) => inner.iter().collect(),
        }
    }

    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        self.collect(&mut names);
        names
    }

    fn collect<'a>(&'a self, names: &mut Vec<&'a str>) {
        match self {
            Pattern::Bind(name) => names.push(name),
            Pattern::Or(sides) => sides[0].collect(names),
            other => {
                for part in other.parts() {
                    part.collect(names);
                }
            }
        }
    }
}

impl Parser {
    pub(super) fn pattern(&mut self) -> Result<Pattern, Error> {
        self.deeper()?;
        let first = self.one_pattern()?;
        self.distinct(&first)?;
        let mut sides = vec![first];
        while self.peek() == Some(&Token::Pipe) {
            self.pos += 1;
            self.skip_newlines();
            let side = self.one_pattern()?;
            self.distinct(&side)?;
            self.same_names(&sides[0], &side)?;
            sides.push(side);
        }
        self.nesting -= 1;
        Ok(if sides.len() == 1 {
            sides.remove(0)
        } else {
            Pattern::Or(sides)
        })
    }

    fn distinct(&self, pattern: &Pattern) -> Result<(), Error> {
        let mut seen = HashSet::new();
        match pattern.names().into_iter().find(|name| !seen.insert(*name)) {
            Some(name) => Err(self.error(format!("the name '{name}' is listed twice"))),
            None => Ok(()),
        }
    }

    fn same_names(&self, left: &Pattern, right: &Pattern) -> Result<(), Error> {
        let left: HashSet<&str> = left.names().into_iter().collect();
        let right: HashSet<&str> = right.names().into_iter().collect();
        match left.symmetric_difference(&right).min() {
            Some(name) => Err(self.error(format!(
                "the name '{name}' is missing on one side of '|' in a pattern"
            ))),
            None => Ok(()),
        }
    }

    fn one_pattern(&mut self) -> Result<Pattern, Error> {
        match self.advance() {
            Some(Token::Ident(name)) if name == "_" => Ok(Pattern::Wildcard),
            Some(Token::Number(n)) => Ok(Pattern::Literal(Expr::Number(n))),
            Some(Token::Minus) => match self.advance() {
                Some(Token::Number(n)) => Ok(Pattern::Literal(Expr::Number(-n))),
                _ => Err(self.error("expected a number after '-' in a pattern".to_string())),
            },
            Some(Token::Str(text)) => Ok(Pattern::Literal(Expr::Str(text))),
            Some(Token::True) => Ok(Pattern::Literal(Expr::Bool(true))),
            Some(Token::False) => Ok(Pattern::Literal(Expr::Bool(false))),
            Some(Token::NoneKeyword) => Ok(Pattern::Literal(Expr::None)),
            Some(Token::Ident(name)) => {
                if self.peek() == Some(&Token::Dot) {
                    let owner = self.mention(Role::Use);
                    self.pos += 1;
                    let variant = self.identifier()?;
                    let at = self.mention(Role::Member(Some(owner)));
                    let inner = self.inner_patterns()?;
                    Ok(Pattern::Variant {
                        enum_name: Some(name),
                        variant,
                        inner,
                        at,
                    })
                } else if name.starts_with(char::is_uppercase) {
                    let at = self.mention(Role::Member(None));
                    let inner = self.inner_patterns()?;
                    Ok(Pattern::Variant {
                        enum_name: None,
                        variant: name,
                        inner,
                        at,
                    })
                } else {
                    self.mention(Role::Let);
                    Ok(Pattern::Bind(name))
                }
            }
            Some(token) => Err(self.error(format!("expected a pattern, got {token}"))),
            None => Err(self.error("expected a pattern, got end of input".to_string())),
        }
    }

    fn inner_patterns(&mut self) -> Result<Vec<Pattern>, Error> {
        let mut inner = Vec::new();
        if self.peek() != Some(&Token::LeftParen) {
            return Ok(inner);
        }
        self.pos += 1;
        loop {
            inner.push(self.pattern()?);
            match self.advance() {
                Some(Token::Comma) => {}
                Some(Token::RightParen) => return Ok(inner),
                Some(token) => {
                    return Err(self.error(format!("expected ',' or ')', got {token}")));
                }
                None => return Err(self.error("pattern is never closed".to_string())),
            }
        }
    }
}
