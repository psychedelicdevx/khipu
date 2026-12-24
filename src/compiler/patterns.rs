use std::rc::Rc;
use std::sync::Arc;

use super::{Code, Compiler, PatternTest};
use crate::parser::{Expr, Pattern};
use crate::shape::Shape;
use crate::value::Value;

impl Compiler<'_> {
    pub(super) fn pattern(&mut self, pattern: &Pattern, subject: u32) -> Option<usize> {
        let plain = |inner: &Pattern| matches!(inner, Pattern::Bind(_) | Pattern::Wildcard);
        let test = match pattern {
            Pattern::Or(sides) if sides.len() == 1 => return self.pattern(&sides[0], subject),
            Pattern::Wildcard => return None,
            Pattern::Bind(name) => {
                self.emit(Code::GetLocal(subject));
                self.bind(name);
                return None;
            }
            Pattern::Literal(literal) => {
                let value = match literal {
                    Expr::Number(n) => Value::Number(*n),
                    Expr::Str(text) => Value::str(text),
                    Expr::Bool(b) => Value::Bool(*b),
                    _ => Value::None,
                };
                PatternTest::Value {
                    slot: subject,
                    constant: self.constant(value),
                }
            }
            Pattern::Variant {
                enum_name,
                variant,
                inner,
                ..
            } if inner.iter().all(plain) => {
                let test = PatternTest::Variant {
                    slot: subject,
                    enum_name: enum_name.as_deref().map(Rc::from),
                    variant: Rc::from(variant.as_str()),
                    arity: inner.len() as u32,
                };
                let fail = self.test(test);
                for part in inner {
                    self.bind(match part {
                        Pattern::Bind(name) => name,
                        _ => "_",
                    });
                }
                return Some(fail);
            }
            _ => {
                let names = pattern.names();
                let test = PatternTest::Shape {
                    slot: subject,
                    names: names.len() as u32,
                    shape: Arc::new(Shape::of(pattern, &names)),
                };
                let fail = self.test(test);
                for name in names {
                    self.bind(name);
                }
                return Some(fail);
            }
        };
        Some(self.test(test))
    }

    fn test(&mut self, test: PatternTest) -> usize {
        let patterns = &mut self.current().proto.patterns;
        patterns.push(test);
        let index = (patterns.len() - 1) as u32;
        self.emit(Code::Test(index, 0))
    }
}
