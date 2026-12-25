use std::collections::HashSet;

use super::{Error, Expr, Parser, Pattern, PatternField, Role, Token};

impl Pattern {
    #[must_use]
    pub fn parts(&self) -> Vec<&Pattern> {
        match self {
            Pattern::Wildcard | Pattern::Bind(_) | Pattern::Literal(_) | Pattern::Range(..) => {
                Vec::new()
            }
            Pattern::Variant { inner, .. } | Pattern::Or(inner) => inner.iter().collect(),
            Pattern::Fields(_, fields) => fields.iter().map(|field| &field.pattern).collect(),
            Pattern::List { first, rest, last } => {
                first.iter().chain(rest.as_deref()).chain(last).collect()
            }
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
            let noted = self.index.mentions.len();
            let side = self.one_pattern()?;
            for mention in &mut self.index.mentions[noted..] {
                if mention.role == Role::Let {
                    mention.role = Role::Assign;
                }
            }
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
            Some(Token::Number(n)) => self.number_or_range(n),
            Some(Token::Minus) => {
                let n = self.number_after_minus()?;
                self.number_or_range(n)
            }
            Some(Token::Str(text)) => Ok(Pattern::Literal(Expr::Str(text))),
            Some(Token::True) => Ok(Pattern::Literal(Expr::Bool(true))),
            Some(Token::False) => Ok(Pattern::Literal(Expr::Bool(false))),
            Some(Token::NoneKeyword) => Ok(Pattern::Literal(Expr::None)),
            Some(Token::LeftBrace) => Ok(Pattern::Fields(None, self.pattern_fields(None)?)),
            Some(Token::LeftBracket) => self.list_pattern(),
            Some(Token::Ident(name))
                if name.starts_with(char::is_uppercase)
                    && self.peek() == Some(&Token::LeftBrace) =>
            {
                let owner = self.mention(Role::Use);
                self.pos += 1;
                let fields = self.pattern_fields(Some(owner))?;
                Ok(Pattern::Fields(Some(name), fields))
            }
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

    fn number_after_minus(&mut self) -> Result<f64, Error> {
        match self.advance() {
            Some(Token::Number(n)) => Ok(-n),
            _ => Err(self.error("expected a number after '-' in a pattern".to_string())),
        }
    }

    fn number_or_range(&mut self, from: f64) -> Result<Pattern, Error> {
        let closed = match self.peek() {
            Some(Token::DotDot) => false,
            Some(Token::DotDotEqual) => true,
            _ => return Ok(Pattern::Literal(Expr::Number(from))),
        };
        self.pos += 1;
        let to = match self.advance() {
            Some(Token::Number(n)) => n,
            Some(Token::Minus) => self.number_after_minus()?,
            _ => {
                return Err(self.error("expected the last number of a range in a pattern".into()));
            }
        };
        if from > to || from == to && !closed {
            let dots = if closed { "..=" } else { ".." };
            return Err(self.error(format!(
                "nothing fits the range {from}{dots}{to} in a pattern"
            )));
        }
        Ok(Pattern::Range(from, to, closed))
    }

    fn pattern_fields(&mut self, owner: Option<usize>) -> Result<Vec<PatternField>, Error> {
        let mut fields: Vec<PatternField> = Vec::new();
        let mut seen = HashSet::new();
        loop {
            self.skip_newlines();
            let (name, plain) = match self.advance() {
                Some(Token::RightBrace) => return Ok(fields),
                Some(Token::Ident(name)) => (name, true),
                Some(Token::Str(name)) => (name, false),
                Some(token) => {
                    return Err(self.error(format!("expected a field name, got {token}")));
                }
                None => return Err(self.error("pattern is never closed".to_string())),
            };
            if !seen.insert(name.clone()) {
                return Err(self.error(format!("field '{name}' is listed twice")));
            }
            let at = if plain {
                self.mention(Role::Member(owner))
            } else {
                0
            };
            let pattern = if plain && self.peek() != Some(&Token::Colon) {
                self.mention(Role::Let);
                Pattern::Bind(name.clone())
            } else {
                self.expect(Token::Colon)?;
                self.pattern()?
            };
            fields.push(PatternField { name, pattern, at });
            if self.closes_pattern(&Token::RightBrace)? {
                return Ok(fields);
            }
        }
    }

    fn list_pattern(&mut self) -> Result<Pattern, Error> {
        let (mut first, mut rest, mut last) = (Vec::new(), None, Vec::new());
        loop {
            self.skip_newlines();
            match self.peek() {
                Some(Token::RightBracket) => {
                    self.pos += 1;
                    break;
                }
                Some(Token::DotDot) => {
                    self.advance();
                    if rest.is_some() {
                        return Err(self.error("'..' is listed twice".to_string()));
                    }
                    rest = Some(Box::new(match self.peek() {
                        Some(Token::Ident(_)) => match self.identifier()? {
                            name if name == "_" => Pattern::Wildcard,
                            name => {
                                self.mention(Role::Let);
                                Pattern::Bind(name)
                            }
                        },
                        _ => Pattern::Wildcard,
                    }));
                }
                None => return Err(self.error("pattern is never closed".to_string())),
                _ if rest.is_some() => last.push(self.pattern()?),
                _ => first.push(self.pattern()?),
            }
            if self.closes_pattern(&Token::RightBracket)? {
                break;
            }
        }
        Ok(Pattern::List { first, rest, last })
    }

    fn closes_pattern(&mut self, closing: &Token) -> Result<bool, Error> {
        self.skip_newlines();
        match self.advance() {
            Some(Token::Comma) => Ok(false),
            Some(token) if token == *closing => Ok(true),
            Some(token) => Err(self.error(format!("expected ',' or {closing}, got {token}"))),
            None => Err(self.error("pattern is never closed".to_string())),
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
