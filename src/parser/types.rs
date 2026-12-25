use std::collections::HashMap;

use super::{Expr, Name, Parser, Role, Stmt, Type};
use crate::error::Error;
use crate::lexer::Token;

const LARGEST: usize = 1000;

#[derive(Default)]
pub(super) struct Types {
    known: HashMap<String, Type>,
    broken: HashMap<String, String>,
}

struct Reading<'a> {
    written: &'a HashMap<String, Type>,
    open: Vec<&'a str>,
    size: usize,
}

impl<'a> Reading<'a> {
    fn whole(&mut self, ty: &'a Type) -> Option<Type> {
        self.size += 1;
        if self.size > LARGEST {
            return None;
        }
        Some(match ty {
            Type::Named(name, args) if args.is_empty() => match self.written.get_key_value(name) {
                Some((name, _)) if self.open.contains(&name.as_str()) => return None,
                Some((name, inner)) => {
                    self.open.push(name);
                    let inner = self.whole(inner)?;
                    self.open.pop();
                    Type::Alias(Name::from(&**name), Box::new(inner))
                }
                None => ty.clone(),
            },
            Type::Named(name, args) => Type::Named(name.clone(), self.all(args)?),
            Type::List(inner) => Type::List(Box::new(self.whole(inner)?)),
            Type::Set(inner) => Type::Set(Box::new(self.whole(inner)?)),
            Type::Map(key, value) => {
                Type::Map(Box::new(self.whole(key)?), Box::new(self.whole(value)?))
            }
            Type::Optional(inner) => Type::Optional(Box::new(self.whole(inner)?)),
            Type::Function(params, returns) => {
                Type::Function(self.all(params)?, Box::new(self.whole(returns)?))
            }
            other => other.clone(),
        })
    }

    fn all(&mut self, types: &'a [Type]) -> Option<Vec<Type>> {
        types.iter().map(|ty| self.whole(ty)).collect()
    }
}

impl Parser {
    pub(super) fn names_a_type(&self, at: usize) -> bool {
        matches!(
            self.tokens.get(at..at + 3),
            Some([(Token::Ident(word), _), (Token::Ident(_), _), (Token::Equals, _)]) if word == "type"
        )
    }

    pub(super) fn read_types(&mut self) {
        let mut written = HashMap::new();
        for at in 0..self.tokens.len() {
            if !self.names_a_type(at) {
                continue;
            }
            self.pos = at + 1;
            if let Ok(name) = self.identifier() {
                self.pos += 1;
                if let Ok(ty) = self.parse_type() {
                    written.entry(name).or_insert(ty);
                }
            }
        }
        (self.pos, self.line, self.nesting, self.half) = (0, 1, 0, None);
        self.index.mentions.clear();
        for name in written.keys() {
            let mut reading = Reading {
                written: &written,
                open: vec![name],
                size: 0,
            };
            match reading.whole(&written[name]) {
                Some(ty) => self.types.known.insert(name.clone(), ty).is_some(),
                None => {
                    let why = if reading.size > LARGEST {
                        format!("the type '{name}' is too large")
                    } else {
                        format!("the type '{name}' is made of itself")
                    };
                    self.types.broken.insert(name.clone(), why).is_some()
                }
            };
        }
    }

    pub(super) fn type_of_name(&self, name: String, args: Vec<Type>) -> Type {
        match self.types.known.get(&name) {
            Some(ty) if args.is_empty() => Type::Alias(Name::from(&*name), Box::new(ty.clone())),
            _ => Type::Named(name, args),
        }
    }

    pub(super) fn type_statement(&mut self) -> Result<Stmt, Error> {
        self.pos += 1;
        let name = self.identifier()?;
        self.mention(Role::Let);
        if self.blocks > 0 {
            return Err(self
                .error("a type name can only be written at the top level of a file".to_string()));
        }
        if !name.starts_with(char::is_uppercase) {
            return Err(self.error(format!(
                "type names start with a capital letter, so '{name}' cannot be one"
            )));
        }
        self.pos += 1;
        let ty = self.parse_type()?;
        if let Some(why) = self.types.broken.get(&name) {
            return Err(self.error(why.clone()));
        }
        let shown = Expr::Str(ty.to_string());
        let ty = Type::Alias(Name::from(&*name), Box::new(ty));
        Ok(Stmt::Let(name, Some(ty), shown))
    }
}

#[must_use]
pub fn named_type(stmt: &Stmt) -> Option<(&Name, &Type)> {
    match stmt {
        Stmt::Let(name, Some(Type::Alias(own, ty)), Expr::Str(_)) if *own.text == **name => {
            Some((own, ty))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
