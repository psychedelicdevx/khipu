use super::{Checker, placed};
use crate::arguments::{literal, name, needed, no_names, places, wrong_count};
use crate::error::Error;
use crate::parser::{Expr, StructDecl, Type};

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

    pub(super) fn arranged<'a>(
        &self,
        label: &str,
        all: usize,
        args: &'a [Expr],
        shape: Option<&Shape>,
    ) -> Result<Vec<(usize, &'a Expr)>, Error> {
        let names: Vec<&String> = args.iter().filter_map(name).collect();
        let given = args.len() - names.len();
        let needed = shape.map_or(all, |shape| shape.needed);
        let places = match shape {
            _ if names.is_empty() && (needed..=all).contains(&given) => Vec::new(),
            _ if names.is_empty() => return self.fail(wrong_count(label, needed, all, given)),
            None => return self.fail(no_names(label)),
            Some(shape) => places(label, &shape.params, needed, given, &names)
                .or_else(|message| self.fail(message))?,
        };
        let named = args[given..].iter().map(|arg| match arg {
            Expr::Named(_, value) => &**value,
            other => other,
        });
        Ok(args[..given]
            .iter()
            .enumerate()
            .chain(places.into_iter().zip(named))
            .collect())
    }

    fn default(&mut self, name: &str, value: &Expr, expected: &Type) -> Result<(), Error> {
        let actual = self.wanting(value, expected.clone())?;
        self.expect(&actual, expected, || {
            format!("'{name}' should be {expected}, got {actual}")
        })
        .map_err(|error| placed(value, error))
    }

    pub(super) fn field_defaults(&mut self, decl: &StructDecl) -> Result<(), Error> {
        for (field, value) in &decl.defaults {
            let ty = decl.fields.iter().find(|(name, _)| name == field);
            if let Some((_, ty)) = ty {
                let expected = self.resolve(ty)?;
                self.default(&format!("{}.{field}", decl.name), value, &expected)?;
            }
        }
        Ok(())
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
                        self.default(param, default, &expected)
                    }
                    _ => Ok(()),
                });
        self.generics.pop();
        result
    }
}
