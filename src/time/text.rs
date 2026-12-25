use super::zone::{Reader, clock};
use super::{Moment, days, length};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const PARTS: [&str; 22] = [
    "yyyy", "yy", "MMMM", "MMM", "MM", "M", "dd", "d", "EEEE", "EEE", "HH", "H", "hh", "h", "mm",
    "m", "ss", "s", "SSS", "a", "XXX", "z",
];
const LONGEST: f64 = 1e12;
const UNITS: [(&str, f64); 5] = [
    ("d", 86_400.0),
    ("h", 3600.0),
    ("m", 60.0),
    ("s", 1.0),
    ("ms", 0.001),
];

#[must_use]
pub fn month(month: i64) -> &'static str {
    MONTHS[(month - 1).rem_euclid(12) as usize]
}

fn weekday(year: i64, month: i64, day: i64) -> &'static str {
    WEEKDAYS[(days(year, month, day) + 3).rem_euclid(7) as usize]
}

enum Piece<'a> {
    Part(&'a str),
    Text(String),
}

fn pieces(pattern: &str) -> Result<Vec<Piece<'_>>, String> {
    let mut found = Vec::new();
    let mut left = pattern;
    while let Some(first) = left.chars().next() {
        if first.is_ascii_alphabetic() {
            let end = left.find(|c: char| c != first).unwrap_or(left.len());
            let (part, rest) = left.split_at(end);
            if !PARTS.contains(&part) {
                return Err(format!(
                    "'{part}' has no meaning in a time pattern, which is made of {}, and text between single quotes",
                    PARTS.join(" ")
                ));
            }
            found.push(Piece::Part(part));
            left = rest;
        } else if let Some(quoted) = left.strip_prefix('\'') {
            let mut text = String::new();
            left = quoted;
            loop {
                let Some((before, rest)) = left.split_once('\'') else {
                    return Err(format!(
                        "a single quote is never closed in the time pattern \"{pattern}\""
                    ));
                };
                text.push_str(before);
                left = rest;
                match left.strip_prefix('\'') {
                    Some(rest) if !(before.is_empty() && text.is_empty()) => {
                        text.push('\'');
                        left = rest;
                    }
                    _ => break,
                }
            }
            found.push(Piece::Text(if text.is_empty() {
                "'".to_string()
            } else {
                text
            }));
        } else {
            let end = left.find(|c: char| c.is_ascii_alphabetic() || c == '\'');
            let (text, rest) = left.split_at(end.unwrap_or(left.len()));
            found.push(Piece::Text(text.to_string()));
            left = rest;
        }
    }
    Ok(found)
}

pub fn format(moment: &Moment, pattern: &str) -> Result<String, String> {
    let mut out = String::new();
    let [year, month, day, hour, minute, second, millisecond] = moment.fields();
    let half = (hour + 11) % 12 + 1;
    for piece in pieces(pattern)? {
        let part = match piece {
            Piece::Text(text) => {
                out.push_str(&text);
                continue;
            }
            Piece::Part(part) => part,
        };
        let number = match part.as_bytes()[0] {
            b'y' if part == "yy" => year % 100,
            b'y' => year,
            b'M' => month,
            b'd' => day,
            b'H' => hour,
            b'h' => half,
            b'm' => minute,
            b's' => second,
            _ => millisecond,
        };
        match part {
            "MMMM" => out.push_str(self::month(month)),
            "MMM" => out.push_str(&self::month(month)[..3]),
            "EEEE" => out.push_str(weekday(year, month, day)),
            "EEE" => out.push_str(&weekday(year, month, day)[..3]),
            "a" => out.push_str(if hour < 12 { "AM" } else { "PM" }),
            "XXX" => out.push_str(&zulu(moment.offset)),
            "z" => out.push_str(&moment.short),
            _ => out.push_str(&format!("{number:0width$}", width = part.len())),
        }
    }
    Ok(out)
}

fn zulu(offset: i64) -> String {
    if offset == 0 {
        "Z".to_string()
    } else {
        clock(offset)
    }
}

#[must_use]
pub fn iso(moment: &Moment) -> String {
    let [year, month, day, hour, minute, second, millisecond] = moment.fields();
    let part = if millisecond == 0 {
        String::new()
    } else {
        format!(".{millisecond:03}")
    };
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{part}{}",
        zulu(moment.offset)
    )
}

#[must_use]
pub fn http(seconds: i64) -> String {
    let [year, month, day, hour, minute, second, _] = super::fields(seconds.saturating_mul(1000));
    format!(
        "{}, {day:02} {} {year:04} {hour:02}:{minute:02}:{second:02} GMT",
        &weekday(year, month, day)[..3],
        &self::month(month)[..3],
    )
}

struct Read {
    date: [i64; 3],
    clock: [i64; 3],
    millisecond: i64,
    offset: i64,
    afternoon: Option<bool>,
    weekday: Option<usize>,
}

impl Read {
    fn new() -> Read {
        Read {
            date: [1970, 1, 1],
            clock: [0; 3],
            millisecond: 0,
            offset: 0,
            afternoon: None,
            weekday: None,
        }
    }

    fn finish(self) -> Option<(i64, i64)> {
        let [year, month, day] = self.date;
        let [mut hour, minute, second] = self.clock;
        if let Some(afternoon) = self.afternoon {
            if !(1..=12).contains(&hour) {
                return None;
            }
            hour = hour % 12 + if afternoon { 12 } else { 0 };
        }
        let last = if minute == 59 { 60 } else { 59 };
        let fits = (1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=length(year, month)).contains(&day)
            && hour < 24
            && minute < 60
            && second <= last;
        if !fits {
            return None;
        }
        let number = days(year, month, day);
        let same = |weekday| (number + 3).rem_euclid(7) == weekday as i64;
        if !self.weekday.is_none_or(same) {
            return None;
        }
        let wall = number * 86_400 + hour * 3600 + minute * 60 + second;
        Some(((wall - self.offset) * 1000 + self.millisecond, self.offset))
    }
}

fn named(reader: &mut Reader, names: &[&str], short: bool) -> Option<usize> {
    let at = names.iter().position(|name| {
        let name = if short { &name[..3] } else { name };
        let start = reader.0.get(..name.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(name))
    })?;
    let length = if short { 3 } else { names[at].len() };
    reader.0 = &reader.0[length..];
    Some(at)
}

fn zone(reader: &mut Reader) -> Option<i64> {
    if reader.eat("Z") || reader.eat("z") {
        return Some(0);
    }
    reader.offset()
}

fn read_iso(text: &str) -> Option<(i64, i64)> {
    let mut reader = Reader(text);
    let mut read = Read::new();
    for (at, digits) in [4, 2, 2].into_iter().enumerate() {
        if at > 0 && !reader.eat("-") {
            return None;
        }
        read.date[at] = reader.number(digits, digits)?;
    }
    if reader.0.is_empty() {
        return read.finish();
    }
    if !(reader.eat("T") || reader.eat("t") || reader.eat(" ")) {
        return None;
    }
    read.clock[0] = reader.number(2, 2)?;
    read.clock[1] = reader.eat(":").then(|| reader.number(2, 2))??;
    if reader.eat(":") {
        read.clock[2] = reader.number(2, 2)?;
        if reader.eat(".") || reader.eat(",") {
            read.millisecond = fraction(&mut reader)?;
        }
    }
    if !reader.0.is_empty() {
        reader.eat(" ");
        read.offset = zone(&mut reader)?;
    }
    reader.0.is_empty().then(|| read.finish())?
}

fn fraction(reader: &mut Reader) -> Option<i64> {
    let digits = reader.0.bytes().take_while(u8::is_ascii_digit);
    let (digits, rest) = reader.0.split_at(digits.count());
    reader.0 = rest;
    let three: String = digits.chars().chain("00".chars()).take(3).collect();
    (!digits.is_empty()).then(|| three.parse().ok())?
}

fn read_http(text: &str) -> Option<(i64, i64)> {
    let mut reader = Reader(text);
    let mut read = Read::new();
    read.weekday = named(&mut reader, &WEEKDAYS, true);
    if read.weekday.is_some() && !reader.eat(", ") {
        return None;
    }
    read.date[2] = reader.number(1, 2)?;
    reader.eat(" ").then_some(())?;
    read.date[1] = named(&mut reader, &MONTHS, true)? as i64 + 1;
    reader.eat(" ").then_some(())?;
    read.date[0] = reader.number(4, 4)?;
    reader.eat(" ").then_some(())?;
    read.clock[0] = reader.number(2, 2)?;
    read.clock[1] = reader.eat(":").then(|| reader.number(2, 2))??;
    if reader.eat(":") {
        read.clock[2] = reader.number(2, 2)?;
    }
    reader.eat(" ").then_some(())?;
    if !(reader.eat("GMT") || reader.eat("UTC")) {
        read.offset = reader.offset()?;
    }
    reader.0.is_empty().then(|| read.finish())?
}

#[must_use]
pub fn parse(text: &str) -> Option<(i64, i64)> {
    read_iso(text).or_else(|| read_http(text))
}

pub fn parse_as(text: &str, pattern: &str) -> Result<Option<(i64, i64)>, String> {
    let pieces = pieces(pattern)?;
    let has = |letter: char| {
        let is = |piece: &Piece| matches!(piece, Piece::Part(part) if part.starts_with(letter));
        pieces.iter().any(is)
    };
    if has('z') {
        return Err("a time cannot be read by 'z', a zone's short name stands for several zones; read an offset with XXX".to_string());
    }
    if has('h') != has('a') {
        return Err(format!(
            "reading a time by \"{pattern}\" needs both h and a, or H for hours from 0 to 23"
        ));
    }
    Ok(read_as(text, &pieces))
}

fn read_as(text: &str, pieces: &[Piece]) -> Option<(i64, i64)> {
    let mut reader = Reader(text);
    let mut read = Read::new();
    for piece in pieces {
        let part = match piece {
            Piece::Part(part) => *part,
            Piece::Text(text) if reader.eat(text) => continue,
            Piece::Text(_) => return None,
        };
        let short = part.len() == 3;
        let mut number = || {
            let least = part.len();
            reader.number(least, least.max(2))
        };
        match part {
            "yy" => read.date[0] = 2000 + number()?,
            "yyyy" => read.date[0] = number()?,
            "MM" | "M" => read.date[1] = number()?,
            "dd" | "d" => read.date[2] = number()?,
            "HH" | "H" | "hh" | "h" => read.clock[0] = number()?,
            "mm" | "m" => read.clock[1] = number()?,
            "ss" | "s" => read.clock[2] = number()?,
            "SSS" => read.millisecond = number()?,
            "MMMM" | "MMM" => read.date[1] = named(&mut reader, &MONTHS, short)? as i64 + 1,
            "EEEE" | "EEE" => read.weekday = Some(named(&mut reader, &WEEKDAYS, short)?),
            "a" => read.afternoon = Some(half(&mut reader)?),
            _ => read.offset = zone(&mut reader)?,
        }
    }
    reader.0.is_empty().then(|| read.finish())?
}

fn half(reader: &mut Reader) -> Option<bool> {
    let half = reader.0.get(..2)?.to_ascii_uppercase();
    reader.0 = &reader.0[2..];
    match half.as_str() {
        "AM" => Some(false),
        "PM" => Some(true),
        _ => None,
    }
}

pub fn duration(seconds: f64) -> Result<String, String> {
    if !(-LONGEST..=LONGEST).contains(&seconds) {
        return Err(format!(
            "Time.duration needs at most {LONGEST} seconds, got {seconds}"
        ));
    }
    let sign = if seconds < 0.0 { "-" } else { "" };
    let micros = (seconds.abs() * 1e6).round();
    if micros == 0.0 {
        return Ok("0s".to_string());
    }
    if micros < 1e6 {
        return Ok(format!("{sign}{}ms", micros / 1000.0));
    }
    let millis = (seconds.abs() * 1000.0).round() as i64;
    let whole = [
        (millis / 86_400_000, "d"),
        (millis / 3_600_000 % 24, "h"),
        (millis / 60_000 % 60, "m"),
    ];
    let mut parts: Vec<String> = whole
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, unit)| format!("{count}{unit}"))
        .collect();
    let left = millis % 60_000;
    if left > 0 {
        parts.push(format!("{}s", left as f64 / 1000.0));
    }
    Ok(format!("{sign}{}", parts.join(" ")))
}

#[must_use]
pub fn parse_duration(text: &str) -> Option<f64> {
    let (sign, mut left) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text),
    };
    let mut units = UNITS.iter();
    let mut total = 0.0;
    loop {
        let end = left.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
        let (number, rest) = left.split_at(end);
        let sound = number.starts_with(|c: char| c.is_ascii_digit()) && !number.ends_with('.');
        let number: f64 = sound.then(|| number.parse().ok())??;
        let letters = rest.find(|c: char| !c.is_ascii_alphabetic());
        let (unit, rest) = rest.split_at(letters.unwrap_or(rest.len()));
        let (_, size) = units.find(|(name, _)| *name == unit)?;
        total += number * size;
        if rest.is_empty() {
            break;
        }
        left = rest.trim_start_matches(' ');
    }
    let total = (total * 1e6).round() / 1e6;
    (total <= LONGEST).then_some(sign * total)
}
