use std::collections::{HashMap, HashSet};

use crate::value::{Fields, Native, Record, Value, charge, expect_text as text};

pub static NATIVES: &[Native] = &[
    Native {
        name: "merge#",
        function: merge,
    },
    Native {
        name: "without#",
        function: without,
    },
];

fn fields(value: &Value, what: &str) -> Result<Fields, String> {
    let Value::Record(record) = value else {
        return Err(format!("{what} needs a record, got {}", value.type_name()));
    };
    let record: &Record = &record.borrow();
    charge(record.len());
    Ok(record
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect())
}

fn merge(args: &[Value]) -> Result<Value, String> {
    let mut merged = fields(&args[0], "merge")?;
    let places: HashMap<_, _> = merged
        .iter()
        .enumerate()
        .map(|(at, (name, _))| (name.clone(), at))
        .collect();
    for (name, value) in fields(&args[1], "merge")? {
        match places.get(&name) {
            Some(&at) => merged[at].1 = value,
            None => merged.push((name, value)),
        }
    }
    Ok(Value::record(merged))
}

fn without(args: &[Value]) -> Result<Value, String> {
    let mut left = fields(&args[0], "without")?;
    let Value::List(names) = &args[1] else {
        return Err(format!(
            "without needs a list of names, got {}",
            args[1].type_name()
        ));
    };
    let names = names.borrow().to_vec();
    let names = names
        .iter()
        .map(|name| text(name, "without"))
        .collect::<Result<HashSet<_>, _>>()?;
    left.retain(|(name, _)| !names.contains(&**name));
    Ok(Value::record(left))
}

#[cfg(test)]
mod tests;
