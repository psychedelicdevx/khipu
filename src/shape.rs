use crate::parser::{Expr, Pattern};
use crate::value::Value;

#[derive(Debug)]
pub enum Shape {
    Any,
    Bind(usize),
    None,
    Bool(bool),
    Number(f64),
    Text(String),
    Variant {
        enum_name: Option<String>,
        variant: String,
        inner: Vec<Shape>,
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
