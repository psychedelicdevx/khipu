use crate::value::{Native, Value, expect_number as number, expect_text as text};

pub mod text;
pub mod zone;

use zone::{Kind, Zone};

pub static NATIVES: [Native; 13] = [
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
    Native {
        name: "time_on#",
        function: on,
    },
    Native {
        name: "time_move#",
        function: moved,
    },
    Native {
        name: "time_start#",
        function: start,
    },
    Native {
        name: "time_days#",
        function: day_number,
    },
    Native {
        name: "time_text#",
        function: written,
    },
    Native {
        name: "time_http#",
        function: http,
    },
    Native {
        name: "time_parse#",
        function: parse,
    },
    Native {
        name: "duration_text#",
        function: duration,
    },
    Native {
        name: "duration_parse#",
        function: parse_duration,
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

#[must_use]
pub const fn length(year: i64, month: i64) -> i64 {
    days(year + month / 12, month % 12 + 1, 1) - days(year, month, 1)
}

#[must_use]
pub fn fields(millis: i64) -> [i64; 7] {
    let (year, month, day) = civil(millis.div_euclid(DAY));
    let clock = millis.rem_euclid(DAY);
    [
        year,
        month,
        day,
        clock / 3_600_000,
        clock / 60_000 % 60,
        clock / 1000 % 60,
        clock % 1000,
    ]
}

pub struct Moment {
    millis: i64,
    offset: i64,
    short: String,
}

impl Moment {
    fn new(unix: &Value, zone: &Zone) -> Result<Moment, String> {
        let millis = millis(unix)?;
        let Kind { offset, short } = zone.at(millis.div_euclid(1000));
        if !(FIRST..=LAST).contains(&(millis + offset * 1000)) {
            return Err(outside(millis as f64 / 1000.0));
        }
        Ok(Moment {
            millis,
            offset,
            short,
        })
    }

    fn fields(&self) -> [i64; 7] {
        fields(self.millis + self.offset * 1000)
    }
}

fn outside(seconds: f64) -> String {
    format!("a Time needs a year from 1 to 9999, and {seconds} seconds from 1970 are outside them")
}

fn millis(seconds: &Value) -> Result<i64, String> {
    let seconds = number(seconds, "Time")?;
    let millis = (seconds * 1000.0).round();
    if (FIRST as f64..=LAST as f64).contains(&millis) {
        return Ok(millis as i64);
    }
    Err(outside(seconds))
}

fn unix(millis: i64) -> Value {
    Value::Number(millis as f64 / 1000.0)
}

fn zone(name: &Value) -> Result<Zone, String> {
    Zone::find(text(name, "a time zone")?)
}

fn at(args: &[Value]) -> Result<Value, String> {
    let zone = zone(&args[1])?;
    let moment = Moment::new(&args[0], &zone)?;
    let numbers = moment.fields().map(|part| Value::Number(part as f64));
    let mut parts = vec![unix(moment.millis)];
    parts.extend(numbers);
    parts.push(Value::Number(moment.offset as f64));
    parts.push(Value::text(zone.name()));
    Ok(Value::list(parts))
}

fn within(value: &Value, what: &str, range: (i64, i64), of: &str) -> Result<i64, String> {
    let given = number(value, what)?;
    let (least, most) = range;
    if given.fract() == 0.0 && (least as f64..=most as f64).contains(&given) {
        return Ok(given as i64);
    }
    Err(format!(
        "{what} needs {of} from {least} to {most}, got {given}"
    ))
}

fn on(args: &[Value]) -> Result<Value, String> {
    let what = text(&args[0], "Time")?;
    let year = within(&args[1], what, (1, 9999), "a year")?;
    let month = within(&args[2], what, (1, 12), "a month")?;
    let last = length(year, month);
    let of = format!("a day in {} {year}", text::month(month));
    let day = within(&args[3], what, (1, last), &of)?;
    let hour = within(&args[4], what, (0, 23), "an hour")?;
    let minute = within(&args[5], what, (0, 59), "a minute")?;
    let second = within(&args[6], what, (0, 59), "a second")?;
    let millisecond = within(&args[7], what, (0, 999), "a millisecond")?;
    let wall = days(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    let seconds = zone(&args[8])?.moment(wall, None);
    Ok(unix(seconds * 1000 + millisecond))
}

fn moved(args: &[Value]) -> Result<Value, String> {
    let what = text(&args[3], "Time")?;
    let count = number(&args[4], what)?;
    if count.fract() != 0.0 {
        return Err(format!("{what} needs a whole number, got {count}"));
    }
    let zone = zone(&args[2])?;
    let moment = Moment::new(&args[0], &zone)?;
    let [mut year, mut month, mut day, ..] = moment.fields();
    let far = || format!("{what} needs a number that stays in the years 1 to 9999, got {count}");
    if count.abs() > 4e6 {
        return Err(far());
    }
    let count = count as i64;
    if what != "add_days" {
        let months = if what == "add_years" { 12 } else { 1 };
        let total = year * 12 + month - 1 + count * months;
        (year, month) = (total.div_euclid(12), total.rem_euclid(12) + 1);
        day = day.min(length(year, month));
    }
    let shift = if what == "add_days" { count } else { 0 };
    let clock = (moment.millis + moment.offset * 1000).rem_euclid(DAY);
    let wall = (days(year, month, day) + shift) * DAY + clock;
    if !(FIRST..=LAST).contains(&wall) {
        return Err(far());
    }
    let offset = number(&args[1], what)?;
    let like = (offset.abs() < 1e6).then_some(offset as i64);
    let seconds = zone.moment(wall.div_euclid(1000), like);
    Ok(unix(seconds * 1000 + wall.rem_euclid(1000)))
}

fn start(args: &[Value]) -> Result<Value, String> {
    let zone = zone(&args[1])?;
    let [year, month, day, ..] = Moment::new(&args[0], &zone)?.fields();
    let today = days(year, month, day);
    let first = match text(&args[2], "Time")? {
        "week" => today - (today + 3).rem_euclid(7),
        "month" => days(year, month, 1),
        "year" => days(year, 1, 1),
        _ => today,
    };
    Ok(unix(zone.moment(first * 86_400, None) * 1000))
}

fn day_number(args: &[Value]) -> Result<Value, String> {
    let year = within(&args[0], "a Time", (0, 10_000), "a year")?;
    let month = within(&args[1], "a Time", (1, 13), "a month")?;
    let first = days(year + month / 13, (month - 1) % 12 + 1, 1);
    Ok(Value::Number(
        first as f64 + number(&args[2], "Time")? - 1.0,
    ))
}

fn written(args: &[Value]) -> Result<Value, String> {
    let moment = Moment::new(&args[0], &zone(&args[1])?)?;
    let written = match &args[2] {
        Value::None => text::iso(&moment),
        pattern => text::format(&moment, text(pattern, "format")?)?,
    };
    Ok(Value::text(written))
}

fn http(args: &[Value]) -> Result<Value, String> {
    Ok(Value::text(text::http(millis(&args[0])?.div_euclid(1000))))
}

fn parse(args: &[Value]) -> Result<Value, String> {
    let source = text(&args[0], "Time.parse")?;
    let read = match &args[1] {
        Value::None => text::parse(source),
        pattern => text::parse_as(source, text(pattern, "Time.parse_as")?)?,
    };
    let inside = read.filter(|(millis, _)| (FIRST..=LAST).contains(millis));
    Ok(inside.map_or(Value::None, |(millis, offset)| {
        Value::list(vec![unix(millis), Value::text(zone::shown(offset))])
    }))
}

fn duration(args: &[Value]) -> Result<Value, String> {
    text::duration(number(&args[0], "Time.duration")?).map(Value::text)
}

fn parse_duration(args: &[Value]) -> Result<Value, String> {
    let read = text::parse_duration(text(&args[0], "Time.parse_duration")?);
    Ok(read.map_or(Value::None, Value::Number))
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
