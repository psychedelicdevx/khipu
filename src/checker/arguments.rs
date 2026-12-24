use super::Checker;
use crate::arguments::{literal, needed};
use crate::error::Error;
use crate::parser::Expr;

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Shape {
    pub params: Vec<String>,
    pub needed: usize,
}

impl Shape {
    pub(super) fn of(params: &[String], defaults: &[Option<Expr>]) -> Self {
        Shape {
            params: params.to_vec(),
            needed: needed(defaults),
        }
    }

    pub(super) fn called_on_a_value(mut self) -> Self {
        if !self.params.is_empty() {
            self.params.remove(0);
            self.needed = self.needed.saturating_sub(1);
        }
        self
    }
}

impl Checker {
    pub(super) fn describe(&mut self, name: &str, value: &Expr) {
        let Expr::Function {
            params, defaults, ..
        } = value
        else {
            return;
        };
        let depth = self.scopes.len();
        if self.shapes.len() < depth {
            self.shapes.resize_with(depth, Default::default);
        }
        self.shapes[depth - 1].insert(name.to_string(), Shape::of(params, defaults));
    }

    pub(super) fn shape(&self, name: &str) -> Option<Shape> {
        let depth = self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(name))?;
        self.shapes.get(depth)?.get(name).cloned()
    }

    pub(super) fn defaults(&mut self, function: &Expr) -> Result<(), Error> {
        let Expr::Function {
            type_params,
            params,
            param_types,
            defaults,
            ..
        } = function
        else {
            return Ok(());
        };
        self.generics.push(type_params.clone());
        let result =
            params
                .iter()
                .zip(param_types)
                .zip(defaults)
                .try_for_each(|((param, ty), default)| match default {
                    Some(default) if literal(default) => {
                        let Some(expected) = self.resolve_option(ty)? else {
                            return Ok(());
                        };
                        let line = self.line;
                        let actual = self.wanting(default, expected.clone())?;
                        if let Expr::Line(at, _) = default {
                            self.line = *at;
                        }
                        self.expect(&actual, &expected, || {
                            format!("'{param}' should be {expected}, got {actual}")
                        })?;
                        self.line = line;
                        Ok(())
                    }
                    _ => Ok(()),
                });
        self.generics.pop();
        result
    }
}
