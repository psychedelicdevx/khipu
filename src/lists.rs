use crate::value::{Native, Value, expect_number as number, expect_text as text};

pub static NATIVES: &[Native] = &[Native {
    name: "whole#",
    function: whole,
}];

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
