use crate::value::{Native, Value, expect_text as text};

pub static NATIVES: &[Native] = &[
    native("trim_start#", trim_start),
    native("trim_end#", trim_end),
];

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

fn trim_start(args: &[Value]) -> Result<Value, String> {
    Ok(Value::str(text(&args[0], "trim_start")?.trim_start()))
}

fn trim_end(args: &[Value]) -> Result<Value, String> {
    Ok(Value::str(text(&args[0], "trim_end")?.trim_end()))
}

#[cfg(test)]
mod tests;
