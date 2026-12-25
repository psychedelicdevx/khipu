use std::net::Ipv6Addr;

use crate::value::{Native, Value, charge, expect_text as text};

pub static NATIVES: [Native; 10] = [
    Native {
        name: "base64#",
        function: base64_native,
    },
    Native {
        name: "base64_decode#",
        function: base64_decode_native,
    },
    Native {
        name: "hex#",
        function: hex_native,
    },
    Native {
        name: "hex_decode#",
        function: hex_decode_native,
    },
    Native {
        name: "url_encode#",
        function: url_encode_native,
    },
    Native {
        name: "url_decode#",
        function: url_decode_native,
    },
    Native {
        name: "url_parse#",
        function: url_parse_native,
    },
    Native {
        name: "url_build#",
        function: url_build_native,
    },
    Native {
        name: "query_parse#",
        function: query_parse_native,
    },
    Native {
        name: "uuid_parse#",
        function: uuid_parse_native,
    },
];

pub(crate) fn expect_data<'a>(value: &'a Value, what: &str) -> Result<&'a [u8], String> {
    let data = match value {
        Value::Str(text) => text.as_bytes(),
        Value::Bytes(bytes) => bytes,
        other => {
            return Err(format!(
                "{what} needs a string or bytes, got {}",
                other.type_name()
            ));
        }
    };
    charge(data.len());
    Ok(data)
}

fn bytes_or_none(found: Option<Vec<u8>>) -> Value {
    found.map_or(Value::None, |bytes| Value::Bytes(bytes.into()))
}

fn base64_native(args: &[Value]) -> Result<Value, String> {
    let mut out = base64(expect_data(&args[0], "Base64.encode")?);
    let (mut url, mut padding) = (false, true);
    if let Value::Record(options) = &args[1] {
        for (name, value) in options.borrow().iter() {
            let option = match &**name {
                "url" => &mut url,
                "padding" => &mut padding,
                other => {
                    return Err(format!(
                        "'options' should have only url and padding, got {other}"
                    ));
                }
            };
            let Value::Bool(value) = value else {
                return Err(format!("'{name}' should be true or false, got {value}"));
            };
            *option = *value;
        }
    }
    if url {
        out = out.replace('+', "-").replace('/', "_");
    }
    if !padding {
        out.truncate(out.trim_end_matches('=').len());
    }
    Ok(Value::text(out))
}

fn base64_strict(text: &str, url: bool) -> Option<Vec<u8>> {
    let body = text.trim_end_matches('=');
    let padding = text.len() - body.len();
    if padding > 2 || padding > 0 && !text.len().is_multiple_of(4) {
        return None;
    }
    let plain = if url {
        if body.contains(['+', '/']) {
            return None;
        }
        body.replace('-', "+").replace('_', "/")
    } else {
        body.to_string()
    };
    let bytes = base64_decode(&plain)?;
    (base64(&bytes).trim_end_matches('=') == plain).then_some(bytes)
}

fn base64_decode_native(args: &[Value]) -> Result<Value, String> {
    let source = text(&args[0], "Base64.decode")?;
    let url = matches!(args[1], Value::Bool(true));
    Ok(bytes_or_none(base64_strict(source, url)))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 15)] as char);
    }
    out
}

fn digit(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|[high, low]| Some(digit(*high)? * 16 + digit(*low)?))
        .collect()
}

fn hex_native(args: &[Value]) -> Result<Value, String> {
    Ok(Value::text(hex(expect_data(&args[0], "Hex.encode")?)))
}

fn hex_decode_native(args: &[Value]) -> Result<Value, String> {
    Ok(bytes_or_none(hex_decode(text(&args[0], "Hex.decode")?)))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push_str(&hex(&[byte]).to_uppercase());
        }
    }
    out
}

fn percent_strict(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut out = parts.next()?.as_bytes().to_vec();
    for part in parts {
        let (pair, rest) = part.as_bytes().split_at_checked(2)?;
        out.push(digit(pair[0])? * 16 + digit(pair[1])?);
        out.extend_from_slice(rest);
    }
    String::from_utf8(out).ok()
}

fn url_encode_native(args: &[Value]) -> Result<Value, String> {
    Ok(Value::text(percent_encode(text(&args[0], "Url.encode")?)))
}

fn url_decode_native(args: &[Value]) -> Result<Value, String> {
    let decoded = percent_strict(text(&args[0], "Url.decode")?);
    Ok(decoded.map_or(Value::None, Value::text))
}

fn query_parse_native(args: &[Value]) -> Result<Value, String> {
    let pairs = text(&args[0], "Url.parse_query")?
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decoded = [name, value].map(|part| Value::text(percent_decode(part)));
            Value::list(decoded.to_vec())
        });
    Ok(Value::list(pairs.collect()))
}

#[derive(Debug, Default, PartialEq)]
struct Url {
    scheme: String,
    user: Option<String>,
    password: Option<String>,
    host: String,
    port: Option<u16>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

const PARTS: [&str; 8] = [
    "scheme", "user", "password", "host", "port", "path", "query", "fragment",
];

fn is_scheme(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte))
}

fn is_host(text: &str) -> bool {
    match text.strip_prefix('[') {
        Some(rest) => rest
            .strip_suffix(']')
            .is_some_and(|address| address.parse::<Ipv6Addr>().is_ok()),
        None => !text.contains([
            ':', '/', '?', '#', '[', ']', '@', '<', '>', '^', '|', '"', '`', '{', '}',
        ]),
    }
}

fn is_out_of_place(c: char) -> bool {
    c.is_whitespace() || c.is_control() || c == '\\'
}

impl Url {
    fn parse(text: &str) -> Option<Url> {
        if text.contains(is_out_of_place) {
            return None;
        }
        let (scheme, rest) = text.split_once(':').filter(|(name, _)| is_scheme(name))?;
        let mut url = Url {
            scheme: scheme.to_ascii_lowercase(),
            ..Url::default()
        };
        let (rest, fragment) = cut(rest, '#');
        let (rest, query) = cut(rest, '?');
        url.fragment = fragment;
        url.query = query;
        let Some(rest) = rest.strip_prefix("//") else {
            url.path = rest.to_string();
            return Some(url);
        };
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        url.path = path.to_string();
        let place = match authority.rsplit_once('@') {
            Some((login, place)) => {
                let (user, password) = cut(login, ':');
                url.user = Some(user.to_string());
                url.password = password;
                place
            }
            None => authority,
        };
        let end = place.rfind(']').map_or(0, |at| at + 1);
        let (host, port) = match place[end..].rfind(':') {
            Some(at) => (&place[..end + at], &place[end + at + 1..]),
            None => (place, ""),
        };
        if !port.is_empty() {
            let digits = port.bytes().all(|byte| byte.is_ascii_digit());
            url.port = Some(port.parse().ok().filter(|_| digits)?);
        }
        url.host = host.to_lowercase();
        let nowhere = host.is_empty() && (url.user.is_some() || url.port.is_some());
        (is_host(host) && !nowhere).then_some(url)
    }

    fn check(&self) -> Result<(), String> {
        if !is_scheme(&self.scheme) {
            return Err(format!(
                "'scheme' should be a name such as https, got '{}'",
                self.scheme
            ));
        }
        if !is_host(&self.host) || self.host.contains(is_out_of_place) {
            return Err(format!(
                "'host' should be a host name or an address, got '{}'",
                self.host
            ));
        }
        for (name, value, ends) in [
            ("user", self.user.as_deref(), ":/?#@"),
            ("password", self.password.as_deref(), "/?#@"),
            ("path", Some(self.path.as_str()), "?#"),
            ("query", self.query.as_deref(), "#"),
            ("fragment", self.fragment.as_deref(), ""),
        ] {
            let value = value.unwrap_or("");
            if let Some(c) = value
                .chars()
                .find(|&c| is_out_of_place(c) || ends.contains(c))
            {
                return Err(format!(
                    "'{name}' should have {c:?} encoded with Url.encode, got '{value}'"
                ));
            }
        }
        if !self.host.is_empty() && !self.path.is_empty() && !self.path.starts_with('/') {
            return Err(format!(
                "'path' should start with / after a host, got '{}'",
                self.path
            ));
        }
        if self.host.is_empty() && (self.user.is_some() || self.port.is_some()) {
            return Err("'host' should not be empty beside a user or a port".to_string());
        }
        Ok(())
    }

    fn build(&self) -> String {
        let mut out = format!("{}:", self.scheme);
        if !self.host.is_empty() || self.path.starts_with('/') {
            out += "//";
        }
        if let Some(user) = &self.user {
            out += user;
            if let Some(password) = &self.password {
                out.push(':');
                out += password;
            }
            out.push('@');
        }
        out += &self.host;
        if let Some(port) = self.port {
            out += &format!(":{port}");
        }
        out += &self.path;
        for (mark, part) in [('?', &self.query), ('#', &self.fragment)] {
            if let Some(part) = part {
                out.push(mark);
                out += part;
            }
        }
        out
    }
}

fn cut(text: &str, at: char) -> (&str, Option<String>) {
    match text.split_once(at) {
        Some((before, after)) => (before, Some(after.to_string())),
        None => (text, None),
    }
}

fn url_parse_native(args: &[Value]) -> Result<Value, String> {
    let Some(url) = Url::parse(text(&args[0], "Url.parse")?) else {
        return Ok(Value::None);
    };
    let maybe = |part: Option<String>| part.map_or(Value::None, Value::text);
    Ok(Value::list(vec![
        Value::text(url.scheme),
        maybe(url.user),
        maybe(url.password),
        Value::text(url.host),
        url.port
            .map_or(Value::None, |port| Value::Number(port.into())),
        Value::text(url.path),
        maybe(url.query),
        maybe(url.fragment),
    ]))
}

fn url_build_native(args: &[Value]) -> Result<Value, String> {
    let part = |at: usize| match &args[at] {
        Value::None => Ok(None),
        Value::Str(part) => Ok(Some(part.to_string())),
        other => Err(format!(
            "'{}' should be a string, got {}",
            PARTS[at],
            other.type_name()
        )),
    };
    let port = match &args[4] {
        Value::None => None,
        Value::Number(n) if n.fract() == 0.0 && (0.0..=65535.0).contains(n) => Some(*n as u16),
        other => {
            return Err(format!(
                "'port' should be a whole number from 0 to 65535, got {other}"
            ));
        }
    };
    let url = Url {
        scheme: part(0)?.unwrap_or_default(),
        user: part(1)?,
        password: part(2)?,
        host: part(3)?.unwrap_or_default(),
        port,
        path: part(5)?.unwrap_or_default(),
        query: part(6)?,
        fragment: part(7)?,
    };
    if url.password.is_some() && url.user.is_none() {
        return Err("'password' should not be given without a user".to_string());
    }
    url.check()?;
    Ok(Value::text(url.build()))
}

pub(crate) fn uuid(bytes: &[u8; 16]) -> String {
    let digits = hex(bytes);
    [
        &digits[..8],
        &digits[8..12],
        &digits[12..16],
        &digits[16..20],
        &digits[20..],
    ]
    .join("-")
}

fn uuid_parse(text: &str) -> Option<[u8; 16]> {
    let text = match text.strip_prefix('{') {
        Some(inside) => inside.strip_suffix('}')?,
        None => text.strip_prefix("urn:uuid:").unwrap_or(text),
    };
    let digits = text.replace('-', "");
    let bytes: [u8; 16] = hex_decode(&digits)?.try_into().ok()?;
    let plain = text.len() == digits.len() || uuid(&bytes).eq_ignore_ascii_case(text);
    plain.then_some(bytes)
}

fn uuid_parse_native(args: &[Value]) -> Result<Value, String> {
    let Some(bytes) = uuid_parse(text(&args[0], "Uuid.parse")?) else {
        return Ok(Value::None);
    };
    Ok(Value::list(vec![
        Value::text(uuid(&bytes)),
        Value::Number((bytes[6] >> 4).into()),
    ]))
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n =
            chunk.iter().fold(0u32, |n, byte| n << 8 | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * index) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub(crate) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for byte in text.trim_end_matches('=').bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => {
                out.push(b' ');
                at += 1;
            }
            b'%' => {
                if let (Some(hi), Some(lo)) = (
                    bytes.get(at + 1).and_then(|h| digit(*h)),
                    bytes.get(at + 2).and_then(|h| digit(*h)),
                ) {
                    out.push(hi * 16 + lo);
                    at += 3;
                } else {
                    out.push(bytes[at]);
                    at += 1;
                }
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests;
