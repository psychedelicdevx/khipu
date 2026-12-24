use crate::value::{Native, Value, expect_number as number, expect_text as text};

pub static NATIVES: [Native; 4] = [
    Native {
        name: "time_wall#",
        function: wall,
    },
    Native {
        name: "time_steady#",
        function: steady,
    },
    Native {
        name: "timer#",
        function: timer,
    },
    Native {
        name: "time_at#",
        function: at,
    },
];

const DAY: i64 = 86_400_000;
const FIRST: i64 = days(1, 1, 1) * DAY;
const LAST: i64 = days(10_000, 1, 1) * DAY - 1;
const LONGEST: f64 = 1e10;

#[must_use]
pub const fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted = (month + 9) % 12;
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[must_use]
pub const fn civil(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

fn millis(seconds: &Value) -> Result<i64, String> {
    let seconds = number(seconds, "Time")?;
    let millis = (seconds * 1000.0).round();
    if (FIRST as f64..=LAST as f64).contains(&millis) {
        return Ok(millis as i64);
    }
    Err(format!(
        "a Time needs a year from 1 to 9999, and {seconds} seconds from 1970 are outside them"
    ))
}

fn parts(millis: i64) -> Value {
    let (year, month, day) = civil(millis.div_euclid(DAY));
    let clock = millis.rem_euclid(DAY);
    let numbers = [
        year,
        month,
        day,
        clock / 3_600_000,
        clock / 60_000 % 60,
        clock / 1000 % 60,
        clock % 1000,
    ];
    let mut parts = vec![Value::Number(millis as f64 / 1000.0)];
    parts.extend(numbers.map(|part| Value::Number(part as f64)));
    Value::list(parts)
}

fn at(args: &[Value]) -> Result<Value, String> {
    millis(&args[0]).map(parts)
}

#[cfg(target_arch = "wasm32")]
fn wall(_: &[Value]) -> Result<Value, String> {
    Err("Time.now is not available in the playground".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn wall(_: &[Value]) -> Result<Value, String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now();
    let millis = match now.duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_millis() as f64,
        Err(before) => -(before.duration().as_millis() as f64),
    };
    Ok(Value::Number(millis / 1000.0))
}

#[cfg(target_arch = "wasm32")]
fn steady(_: &[Value]) -> Result<Value, String> {
    Err("Time.clock is not available in the playground".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn steady(_: &[Value]) -> Result<Value, String> {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed();
    Ok(Value::Number(elapsed.as_secs_f64()))
}

fn timer(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "Time")?;
    let seconds = number(&args[1], name)?;
    let again = matches!(args[2], Value::Bool(true));
    let least = if again { 0.001 } else { 0.0 };
    if !(least..=LONGEST).contains(&seconds) {
        return Err(format!(
            "{name} needs {least} to {LONGEST} seconds, got {seconds}"
        ));
    }
    ring(name, seconds, again)
}

#[cfg(target_arch = "wasm32")]
fn ring(name: &str, _: f64, _: bool) -> Result<Value, String> {
    Err(format!("{name} is not available in the playground"))
}

#[cfg(not(target_arch = "wasm32"))]
fn ring(_: &str, seconds: f64, again: bool) -> Result<Value, String> {
    Ok(Value::Channel(crate::timer::start(seconds, again)))
}

#[cfg(test)]
mod tests;
