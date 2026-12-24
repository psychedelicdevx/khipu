use std::cell::Cell;

use crate::stdlib::order;
use crate::value::{Native, Value, charge, expect_number as number, expect_text as text};

pub static NATIVES: &[Native] = &[
    Native {
        name: "whole#",
        function: whole,
    },
    Native {
        name: "order#",
        function: order_native,
    },
];

fn order_native(args: &[Value]) -> Result<Value, String> {
    let work = Cell::new(0);
    let found = order(&args[0], &args[1], &work)?;
    charge(work.get());
    Ok(Value::Number(f64::from(found as i8)))
}

fn whole(args: &[Value]) -> Result<Value, String> {
    let what = text(&args[0], "whole")?;
    let n = number(&args[1], what)?;
    let low = number(&args[2], what)?;
    if n.fract() != 0.0 {
        return Err(format!("{what} needs a whole number, got {n}"));
    }
    if n < low {
        return Err(format!(
            "{what} needs a whole number of {low} or more, got {n}"
        ));
    }
    Ok(args[1].clone())
}

#[cfg(test)]
mod tests;
