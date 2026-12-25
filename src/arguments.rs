use std::rc::Rc;

use crate::compiler::Proto;
use crate::map::map_of;
use crate::parser::{Expr, MAP_OF};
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

fn is_map(callee: &Expr) -> bool {
    matches!(callee, Expr::Variable(name) if name == MAP_OF)
}

#[must_use]
pub fn written_out(expr: &Expr) -> bool {
    match expr {
        Expr::Line(_, inner) => written_out(inner),
        Expr::List(items) => items.iter().all(written_out),
        Expr::Record(fields) => fields.iter().all(|(_, value)| written_out(value)),
        Expr::Call(callee, parts) if is_map(callee) => {
            let mut parts = parts.as_chunks().0.iter();
            parts.all(|[key, value]| literal(key) && written_out(value))
        }
        other => literal(other),
    }
}

#[must_use]
pub fn value(default: &Expr) -> Value {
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
        Expr::List(items) => Value::list(items.iter().map(value).collect()),
        Expr::Record(fields) => Value::record(
            fields
                .iter()
                .map(|(name, field)| (Rc::from(name.as_str()), value(field)))
                .collect(),
        ),
        Expr::Call(callee, parts) if is_map(callee) => {
            let parts: Vec<Value> = parts.iter().map(value).collect();
            map_of(&parts).unwrap_or(Value::Native(&LEFT_OUT))
        }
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

pub fn places(
    label: &str,
    params: &[String],
    needed: usize,
    given: usize,
    names: &[impl AsRef<str>],
) -> Result<Vec<usize>, String> {
    if given > params.len() {
        let got = given + names.len();
        return Err(wrong_count(label, needed, params.len(), got));
    }
    let mut places = Vec::with_capacity(names.len());
    for name in names.iter().map(AsRef::as_ref) {
        let Some(at) = params.iter().position(|param| param == name) else {
            return Err(format!("{label} has no parameter '{name}'"));
        };
        if at < given || places.contains(&at) {
            return Err(format!("{label} gets '{name}' twice"));
        }
        places.push(at);
    }
    match (given..needed).find(|at| !places.contains(at)) {
        Some(at) => Err(format!("{label} is missing '{}'", params[at])),
        None => Ok(places),
    }
}

pub fn place(
    stack: &mut Vec<Value>,
    base: usize,
    proto: &Proto,
    receiver: usize,
    label: &str,
    names: &[Rc<str>],
) -> Result<(), String> {
    let Some(source) = proto.source.as_deref() else {
        return Err(no_names(label));
    };
    let given = stack.len() - names.len() - base;
    let own = receiver.min(given);
    let places = places(
        label,
        &source.params[own..],
        needed(&source.defaults) - own,
        given - own,
        names,
    )?;
    let named = stack.split_off(base + given);
    stack.extend(
        source.defaults[given..]
            .iter()
            .map(|default| default.as_ref().map_or(Value::None, value)),
    );
    for (at, value) in places.into_iter().zip(named) {
        stack[base + own + at] = value;
    }
    Ok(())
}

#[must_use]
pub fn no_names(label: &str) -> String {
    format!("{label} takes no arguments by name")
}

pub fn spread(defaults: &[(String, Option<Expr>)], args: &[Expr]) -> Option<Vec<Expr>> {
    let given = args.iter().take_while(|arg| name(arg).is_none()).count();
    let mut spread = args[..given].to_vec();
    let mut named = args[given..].iter().peekable();
    for (param, default) in defaults.get(given..)? {
        let next = named.next_if(|arg| name(arg) == Some(param));
        spread.push(match (next, default) {
            (Some(Expr::Named(_, value)), _) => (**value).clone(),
            (_, Some(default)) if literal(default) => default.clone(),
            _ => return None,
        });
    }
    named.next().is_none().then_some(spread)
}

#[must_use]
pub fn name(arg: &Expr) -> Option<&String> {
    match arg {
        Expr::Named(name, _) => Some(name),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
