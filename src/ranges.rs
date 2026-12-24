use crate::value::{List, Native, Value, charge, expect_number};

pub const RANGE: &str = "range#";
pub const TURNS: &str = "turns#";
pub const AFTER: &str = "after#";
pub const EACH: &str = "each#";
pub const KEY: &str = "key#";

pub const END: f64 = 9_007_199_254_740_991.0;
const LONGEST: f64 = 134_217_728.0;

pub const NATIVES: [Native; 5] = [
    Native {
        name: RANGE,
        function: range,
    },
    Native {
        name: TURNS,
        function: turns,
    },
    Native {
        name: AFTER,
        function: after,
    },
    Native {
        name: EACH,
        function: each,
    },
    Native {
        name: KEY,
        function: key,
    },
];

struct Steps {
    start: f64,
    step: f64,
    count: f64,
}

fn steps(args: &[Value]) -> Result<Steps, String> {
    let [start, end, counts, by @ ..] = args else {
        unreachable!("the parser gives a range its bounds")
    };
    let bound = |value: &Value| match value {
        Value::Number(n) if n.fract() == 0.0 => Ok(*n),
        Value::Number(_) => Err("range needs whole numbers".to_string()),
        other => Err(format!("a range needs numbers, got {}", other.type_name())),
    };
    let (start, end) = (bound(start)?, bound(end)?);
    let step = by.first().map_or(Ok(1.0), bound)?;
    if step == 0.0 {
        return Err("a range cannot go by 0".to_string());
    }
    let whole = ((end - start) / step).trunc();
    let reached = start + whole * step == end;
    let count = if (end - start) / step < 0.0 {
        0.0
    } else if reached && matches!(counts, Value::Bool(false)) {
        whole
    } else {
        whole + 1.0
    };
    Ok(Steps { start, step, count })
}

fn range(args: &[Value]) -> Result<Value, String> {
    let Steps { start, step, count } = steps(args)?;
    if step == 1.0 {
        return Ok(Value::range(start as i64, (start + count) as i64));
    }
    if count > LONGEST {
        return Err("a range with 'by' would make a list larger than 1 GB".to_string());
    }
    charge(count as usize);
    let numbers = (0..count as usize).map(|turn| start + turn as f64 * step);
    Ok(Value::from_list(List::Numbers(numbers.collect())))
}

fn turns(args: &[Value]) -> Result<Value, String> {
    Ok(Value::Number(steps(args)?.count))
}

fn after(args: &[Value]) -> Result<Value, String> {
    let end = expect_number(&args[0], "slice")?;
    Ok(Value::Number(if end == -1.0 { END } else { end + 1.0 }))
}

fn each(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Record(record) => {
            let values = record.borrow().values.clone();
            charge(values.len());
            Ok(Value::list(values))
        }
        value @ (Value::List(_) | Value::Str(_)) => Ok(value.clone()),
        other => Err(format!(
            "for needs a list, a string or a record, got {}",
            other.type_name()
        )),
    }
}

fn key(args: &[Value]) -> Result<Value, String> {
    match args {
        [Value::Record(record), Value::Number(turn)] => {
            let record = record.borrow();
            Ok(Value::str(&record.shape[*turn as usize]))
        }
        [_, turn] => Ok(turn.clone()),
        _ => Ok(Value::None),
    }
}

#[cfg(test)]
mod tests;
