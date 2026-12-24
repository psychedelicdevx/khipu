use crate::value::{Native, Value, expect_number as number, expect_text as text};

pub static NATIVES: &[Native] = &[
    native("trim_start#", trim_start),
    native("trim_end#", trim_end),
    native("split_limit#", split_limit),
    native("words#", words),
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

fn split_limit(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "split_limit")?;
    let separator = text(&args[1], "split_limit")?;
    let limit = number(&args[2], "split_limit")? as usize;
    let mut pieces = Vec::new();
    let mut rest = whole;
    while pieces.len() + 1 < limit {
        let next = if separator.is_empty() {
            rest.char_indices().nth(1).map(|(at, _)| rest.split_at(at))
        } else {
            rest.split_once(separator)
        };
        let Some((piece, after)) = next else { break };
        pieces.push(Value::str(piece));
        rest = after;
    }
    pieces.push(Value::str(rest));
    Ok(Value::list(pieces))
}

fn words(args: &[Value]) -> Result<Value, String> {
    let words = text(&args[0], "words")?.split_whitespace();
    Ok(Value::list(words.map(Value::str).collect()))
}

#[cfg(test)]
mod tests;
