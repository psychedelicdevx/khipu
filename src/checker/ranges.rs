use super::{Checker, loosen};
use crate::error::Error;
use crate::parser::{Expr, Type};
use crate::ranges::{AFTER, EACH, KEY, RANGE, TURNS};

impl Checker {
    pub(super) fn range_call(&mut self, name: &str, args: &[Expr]) -> Result<Option<Type>, Error> {
        Ok(Some(match name {
            RANGE => {
                self.bounds("a range", args)?;
                Type::List(Box::new(Type::Number))
            }
            TURNS => {
                self.bounds("a range", args)?;
                Type::Number
            }
            AFTER => {
                self.bounds("a slice", args)?;
                Type::Number
            }
            EACH => match self.wanting(&args[0], Type::List(Box::new(Type::Any)))? {
                Type::Any | Type::Param(_) | Type::Record => Type::Any,
                found @ (Type::List(_) | Type::Str) => found,
                other => {
                    return self.fail(format!(
                        "for needs a list, a string or a record, got {other}"
                    ));
                }
            },
            KEY => match self.expression(&args[0])? {
                Type::List(_) | Type::Str => Type::Number,
                Type::Record => Type::Str,
                _ => Type::Any,
            },
            _ => return Ok(None),
        }))
    }

    fn bounds(&mut self, what: &str, args: &[Expr]) -> Result<(), Error> {
        for arg in args.iter().filter(|arg| !matches!(arg, Expr::Bool(_))) {
            let found = loosen(self.wanting(arg, Type::Number)?);
            self.expect(&found, &Type::Number, || {
                format!("{what} needs numbers, got {found}")
            })?;
        }
        Ok(())
    }
}
