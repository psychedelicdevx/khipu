use crate::parser::{Expr, Pattern};
use crate::value::{Value, charge};

#[derive(Debug)]
pub enum Shape {
    Any,
    Bind(usize),
    None,
    Bool(bool),
    Number(f64),
    Range(f64, f64, bool),
    Text(String),
    Variant {
        enum_name: Option<String>,
        variant: String,
        inner: Vec<Shape>,
    },
    Fields(Option<String>, Vec<(String, Shape)>),
    List {
        first: Vec<Shape>,
        rest: Option<Box<Shape>>,
        last: Vec<Shape>,
    },
    Or(Vec<Shape>),
}

impl Shape {
    #[must_use]
    pub fn of(pattern: &Pattern, names: &[&str]) -> Shape {
        let all = |parts: &[Pattern]| parts.iter().map(|part| Shape::of(part, names)).collect();
        match pattern {
            Pattern::Wildcard => Shape::Any,
            Pattern::Bind(name) => names
                .iter()
                .position(|known| known == name)
                .map_or(Shape::Any, Shape::Bind),
            Pattern::Literal(Expr::Number(n)) => Shape::Number(*n),
            Pattern::Literal(Expr::Str(text)) => Shape::Text(text.clone()),
            Pattern::Literal(Expr::Bool(value)) => Shape::Bool(*value),
            Pattern::Literal(_) => Shape::None,
            Pattern::Variant {
                enum_name,
                variant,
                inner,
                ..
            } => Shape::Variant {
                enum_name: enum_name.clone(),
                variant: variant.clone(),
                inner: all(inner),
            },
            Pattern::Range(from, to, closed) => Shape::Range(*from, *to, *closed),
            Pattern::Fields(owner, fields) => Shape::Fields(
                owner.clone(),
                fields
                    .iter()
                    .map(|field| (field.name.clone(), Shape::of(&field.pattern, names)))
                    .collect(),
            ),
            Pattern::List { first, rest, last } => Shape::List {
                first: all(first),
                rest: rest.as_ref().map(|rest| Box::new(Shape::of(rest, names))),
                last: all(last),
            },
            Pattern::Or(sides) => Shape::Or(all(sides)),
        }
    }

    pub fn matches(&self, value: &Value, found: &mut [Value]) -> Result<bool, String> {
        Ok(match (self, value) {
            (Shape::Any, _) | (Shape::None, Value::None) => true,
            (Shape::Bind(at), _) => {
                found[*at] = value.clone();
                true
            }
            (Shape::Bool(wanted), Value::Bool(given)) => wanted == given,
            (Shape::Number(wanted), Value::Number(given)) => wanted == given,
            (Shape::Range(from, to, closed), Value::Number(given)) => {
                from <= given && (given < to || *closed && given == to)
            }
            (Shape::Text(wanted), Value::Str(given)) => *wanted == **given,
            (
                Shape::Variant {
                    enum_name,
                    variant,
                    inner,
                },
                Value::Enum(given),
            ) => {
                if enum_name
                    .as_ref()
                    .is_some_and(|name| **name != *given.def.name)
                    || *given.def.variants[given.variant].0 != **variant
                {
                    return Ok(false);
                }
                if given.values.len() != inner.len() {
                    return Err(holds(
                        &given.def.name,
                        variant,
                        given.values.len(),
                        inner.len(),
                    ));
                }
                for (shape, value) in inner.iter().zip(&given.values) {
                    if !shape.matches(value, found)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Shape::Fields(None, fields), Value::Record(given)) => {
                let given = given.borrow();
                for (name, shape) in fields {
                    let Some(at) = given.position(name) else {
                        return Ok(false);
                    };
                    if !shape.matches(&given.values[at], found)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Shape::Fields(owner, fields), Value::Instance(given)) => {
                if owner
                    .as_ref()
                    .is_some_and(|owner| **owner != *given.def.name)
                {
                    return Ok(false);
                }
                for (name, shape) in fields {
                    let at = given.def.fields.iter().position(|field| **field == **name);
                    let Some(value) = at.and_then(|at| given.look(at)) else {
                        return Ok(false);
                    };
                    if !shape.matches(&value, found)? {
                        return Ok(false);
                    }
                }
                true
            }
            (Shape::List { first, rest, last }, Value::List(given)) => {
                let given = given.borrow();
                let len = given.len();
                let named = first.len() + last.len();
                if len < named || rest.is_none() && len > named {
                    return Ok(false);
                }
                let places = (0..first.len()).chain(len - last.len()..len);
                for (shape, at) in first.iter().chain(last).zip(places) {
                    if !shape.matches(&given.get(at).unwrap_or(Value::None), found)? {
                        return Ok(false);
                    }
                }
                if let Some(Shape::Bind(at)) = rest.as_deref() {
                    charge(len - named);
                    found[*at] = Value::from_list(given.part(first.len(), len - last.len()));
                }
                true
            }
            (Shape::Or(sides), _) => {
                for side in sides {
                    if side.matches(value, found)? {
                        return Ok(true);
                    }
                }
                false
            }
            _ => false,
        })
    }
}

#[must_use]
pub fn holds(owner: &str, variant: &str, values: usize, names: usize) -> String {
    format!(
        "{owner}.{variant} holds {values} value{}, but the pattern names {names}",
        if values == 1 { "" } else { "s" }
    )
}

#[cfg(test)]
mod tests;
