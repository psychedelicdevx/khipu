use crate::compiler::Proto;
use crate::parser::Expr;
use crate::value::{Native, Value};

pub const MISSING: &str = "missing#";

static LEFT_OUT: Native = Native {
    name: MISSING,
    function: |args| Ok(Value::Bool(args.first().is_some_and(missing))),
};

pub const NATIVES: [Native; 1] = [Native {
    name: MISSING,
    function: LEFT_OUT.function,
}];

#[must_use]
pub fn missing(value: &Value) -> bool {
    matches!(value, Value::Native(native) if native.name == MISSING)
}

#[must_use]
pub fn literal(expr: &Expr) -> bool {
    match expr {
        Expr::Line(_, inner) => literal(inner),
        Expr::Negate(inner) => matches!(**inner, Expr::Number(_)),
        Expr::Number(_) | Expr::Bool(_) | Expr::Str(_) | Expr::None => true,
        _ => false,
    }
}

fn value(default: &Expr) -> Value {
    match default {
        Expr::Line(_, inner) => value(inner),
        Expr::Number(n) => Value::Number(*n),
        Expr::Negate(inner) => match **inner {
            Expr::Number(n) => Value::Number(-n),
            _ => Value::Native(&LEFT_OUT),
        },
        Expr::Bool(b) => Value::Bool(*b),
        Expr::Str(text) => Value::str(text),
        Expr::None => Value::None,
        _ => Value::Native(&LEFT_OUT),
    }
}

#[must_use]
pub fn needed(defaults: &[Option<Expr>]) -> usize {
    defaults.iter().take_while(|one| one.is_none()).count()
}

#[must_use]
pub fn wrong_count(label: &str, needed: usize, all: usize, got: usize) -> String {
    let (word, count) = if needed == all {
        ("", all)
    } else if got < needed {
        ("at least ", needed)
    } else {
        ("at most ", all)
    };
    let s = if count == 1 { "" } else { "s" };
    format!("{label} expects {word}{count} argument{s}, got {got}")
}

fn defaults(proto: &Proto) -> &[Option<Expr>] {
    proto
        .source
        .as_deref()
        .map_or(&[], |source| &source.defaults)
}

pub fn fill(
    stack: &mut Vec<Value>,
    base: usize,
    proto: &Proto,
    receiver: usize,
    label: impl FnOnce() -> String,
) -> Result<(), String> {
    let (all, got) = (proto.arity as usize, stack.len() - base);
    let defaults = defaults(proto);
    let needed = if defaults.is_empty() {
        all
    } else {
        needed(defaults)
    };
    if got < needed || got > all {
        let [needed, all, got] = [needed, all, got].map(|count| count.saturating_sub(receiver));
        return Err(wrong_count(&label(), needed, all, got));
    }
    let left_out = defaults.get(got..).unwrap_or_default();
    stack.extend(left_out.iter().flatten().map(value));
    Ok(())
}

#[cfg(test)]
mod tests;
