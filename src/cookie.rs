use std::rc::Rc;

use crate::value::{Fields, Native, Value, expect_text as text};

pub static NATIVES: [Native; 3] = [
    Native {
        name: "cookie_parse#",
        function: parse_native,
    },
    Native {
        name: "cookie_set#",
        function: set_native,
    },
    Native {
        name: "cookie_delete#",
        function: delete_native,
    },
];

const OPTIONS: [&str; 7] = [
    "path",
    "domain",
    "max_age",
    "expires",
    "secure",
    "http_only",
    "same_site",
];
const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn parse(header: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for pair in header.split(';') {
        let Some((name, value)) = pair.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|inner| inner.strip_suffix('"'))
            .unwrap_or(value);
        if name.is_empty() || found.iter().any(|(seen, _)| seen == name) {
            continue;
        }
        found.push((name.to_string(), value.to_string()));
    }
    found
}

pub fn cookie_header(headers: &Value) -> Option<String> {
    let Value::Record(record) = headers else {
        return None;
    };
    record
        .borrow()
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
        .map(|(_, value)| value.to_string())
}

fn parse_native(args: &[Value]) -> Result<Value, String> {
    let pairs = cookie_header(&args[0]).map(|header| parse(&header));
    let fields: Fields = pairs
        .unwrap_or_default()
        .into_iter()
        .map(|(name, value)| (Rc::from(name.as_str()), Value::str(&value)))
        .collect();
    Ok(Value::record(fields))
}

pub fn http_date(secs: u64) -> String {
    let (year, month, day) = crate::log::civil(secs);
    let clock = secs % 86_400;
    format!(
        "{}, {day:02} {} {year:04} {:02}:{:02}:{:02} GMT",
        WEEKDAYS[(secs / 86_400 % 7) as usize],
        MONTHS[(month - 1) as usize],
        clock / 3600,
        clock % 3600 / 60,
        clock % 60
    )
}

pub fn from_http_date(text: &str) -> Option<u64> {
    let (_, text) = text.split_once(',')?;
    let mut parts = text.split([' ', '-', ':']).filter(|part| !part.is_empty());
    let mut number = |most: u64| {
        let part = parts.next()?;
        let month = MONTHS.iter().position(|m| part.eq_ignore_ascii_case(m));
        let number = month.map_or_else(|| part.parse().ok(), |month| Some(month as u64 + 1))?;
        (number <= most).then_some(number)
    };
    let (day, month, year) = (number(31)?, number(12)?, number(9999)?);
    let seconds = number(23)? * 3600 + number(59)? * 60 + number(60)?;
    let year = match year {
        0..70 => year + 2000,
        70..100 => year + 1900,
        _ => year,
    };
    if day == 0 || month == 0 || year < 1970 {
        return Some(0);
    }
    let (year, month) = if month < 3 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day - 1;
    Some(days.checked_sub(719_468)? * 86_400 + seconds)
}

fn forbidden_in_value(c: char) -> bool {
    c.is_ascii_control() || !c.is_ascii() || matches!(c, ' ' | ';' | ',' | '"' | '\\')
}

fn forbidden_in_name(c: char) -> bool {
    forbidden_in_value(c)
        || matches!(
            c,
            '(' | ')' | '<' | '>' | '@' | ':' | '/' | '[' | ']' | '?' | '=' | '{' | '}' | '\t'
        )
}

fn shown(c: char) -> String {
    if c.is_ascii_graphic() {
        format!("'{c}'")
    } else {
        format!("U+{:04X}", u32::from(c))
    }
}

pub fn whole(value: &Value, what: &str) -> Result<u64, String> {
    match value {
        Value::Number(n) if *n >= 0.0 && n.fract() == 0.0 && *n < 9e15 => Ok(*n as u64),
        Value::Number(n) => Err(format!(
            "'{what}' should be a whole number of seconds from 0 up, got {n}"
        )),
        other => Err(format!(
            "'{what}' should be a number, got {}",
            other.type_name()
        )),
    }
}

fn flag(value: &Value, what: &str) -> Result<bool, String> {
    match value {
        Value::Bool(on) => Ok(*on),
        other => Err(format!(
            "'{what}' should be true or false, got {}",
            other.type_name()
        )),
    }
}

fn attribute(value: &Value, what: &str) -> Result<String, String> {
    let text = text(value, what)?;
    if let Some(c) = text.chars().find(|c| c.is_ascii_control() || *c == ';') {
        return Err(format!(
            "'{what}' has a {} in it, which would end the cookie early",
            shown(c)
        ));
    }
    Ok(text.to_string())
}

pub fn line(name: &str, value: &str, options: &Value) -> Result<String, String> {
    if name.is_empty() {
        return Err("a cookie needs a name, got an empty one".to_string());
    }
    if let Some(c) = name.chars().find(|c| forbidden_in_name(*c)) {
        return Err(format!(
            "cookie name '{name}' has a {}, which RFC 6265 forbids in a name",
            shown(c)
        ));
    }
    if let Some(c) = value.chars().find(|c| forbidden_in_value(*c)) {
        return Err(format!(
            "cookie '{name}' has a {} in its value, which RFC 6265 forbids and a browser would cut the value at",
            shown(c)
        ));
    }
    let Value::Record(record) = options else {
        return Err(format!(
            "'options' should be a record, got {}",
            options.type_name()
        ));
    };
    let mut path = "/".to_string();
    let mut domain = None;
    let mut max_age = None;
    let mut expires = None;
    let mut secure = true;
    let mut http_only = true;
    let mut same_site = "Lax";
    for (option, setting) in record.borrow().iter() {
        match &**option {
            "path" => path = attribute(setting, "path")?,
            "domain" => domain = Some(attribute(setting, "domain")?),
            "max_age" => max_age = Some(whole(setting, "max_age")?),
            "expires" => expires = Some(whole(setting, "expires")?),
            "secure" => secure = flag(setting, "secure")?,
            "http_only" => http_only = flag(setting, "http_only")?,
            "same_site" => {
                same_site = match text(setting, "same_site")? {
                    "strict" => "Strict",
                    "lax" => "Lax",
                    "none" => "None",
                    other => {
                        return Err(format!(
                            "'same_site' should be \"strict\", \"lax\" or \"none\", got \"{other}\""
                        ));
                    }
                }
            }
            other => {
                return Err(format!(
                    "a cookie has no option '{other}', the options are {}",
                    OPTIONS.join(", ")
                ));
            }
        }
    }
    if same_site == "None" && !secure {
        return Err(format!(
            "cookie '{name}' has same_site \"none\" without secure, which browsers reject"
        ));
    }
    let mut out = format!("{name}={value}; Path={path}");
    if let Some(domain) = domain {
        out.push_str(&format!("; Domain={domain}"));
    }
    if let Some(seconds) = max_age {
        out.push_str(&format!("; Max-Age={seconds}"));
    }
    if let Some(at) = expires {
        out.push_str(&format!("; Expires={}", http_date(at)));
    }
    if secure {
        out.push_str("; Secure");
    }
    if http_only {
        out.push_str("; HttpOnly");
    }
    out.push_str(&format!("; SameSite={same_site}"));
    Ok(out)
}

pub fn appended(headers: &Value, line: String) -> Result<Value, String> {
    let Value::Record(record) = headers else {
        return Err(format!(
            "'headers' should be a record, got {}",
            headers.type_name()
        ));
    };
    let mut fields: Fields = Vec::new();
    let mut lines = Vec::new();
    for (name, value) in record.borrow().iter() {
        match value {
            _ if &**name != "set-cookie" => fields.push((name.clone(), value.clone())),
            Value::List(items) => lines.extend(items.borrow().iter()),
            _ => lines.push(value.clone()),
        }
    }
    lines.push(Value::str(&line));
    fields.push((Rc::from("set-cookie"), Value::list(lines)));
    Ok(Value::record(fields))
}

fn set_native(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[1], "Cookie.set")?;
    let value = text(&args[2], "Cookie.set")?;
    appended(&args[0], line(name, value, &args[3])?)
}

pub fn expired(options: &Value) -> Result<Value, String> {
    let Value::Record(record) = options else {
        return Err(format!(
            "'options' should be a record, got {}",
            options.type_name()
        ));
    };
    let mut fields: Fields = record
        .borrow()
        .iter()
        .filter(|(name, _)| !matches!(&***name, "max_age" | "expires"))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    fields.push((Rc::from("max_age"), Value::Number(0.0)));
    Ok(Value::record(fields))
}

fn delete_native(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[1], "Cookie.delete")?;
    appended(&args[0], line(name, "", &expired(&args[2])?)?)
}

#[cfg(test)]
mod tests;
