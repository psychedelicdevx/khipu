use std::fmt::Write;

use crate::encoding::base64;

const WIDTH: usize = 76;
const WORD: usize = 39;
const LONGEST: usize = 254;

pub struct Address {
    pub name: String,
    pub place: String,
}

pub struct Part {
    pub name: String,
    pub kind: String,
    pub data: Vec<u8>,
}

#[derive(Default)]
pub struct Message {
    pub headers: Vec<(String, String)>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub parts: Vec<Part>,
}

fn shown(text: &str) -> String {
    let cut: String = text.chars().take(80).collect();
    let more = if cut.len() < text.len() { "..." } else { "" };
    format!("{cut:?}{more}")
}

pub fn one_line<'a>(what: &str, text: &'a str) -> Result<&'a str, String> {
    if text.chars().any(char::is_control) {
        return Err(format!(
            "'{what}' should be one line without control characters, got {}",
            shown(text)
        ));
    }
    Ok(text.trim())
}

fn fits(place: &str) -> bool {
    let Some((local, domain)) = place.rsplit_once('@') else {
        return false;
    };
    let plain = |c: char| c.is_ascii_graphic() && !"()<>[]:;,\\\"@".contains(c);
    place.len() <= LONGEST
        && [local, domain].iter().all(|side| {
            !side.is_empty()
                && side.chars().all(plain)
                && side.split('.').all(|part| !part.is_empty())
        })
}

impl Address {
    pub fn parse(what: &str, text: &str) -> Result<Address, String> {
        let line = one_line(what, text)?;
        let (name, place) = match line
            .strip_suffix('>')
            .and_then(|line| line.rsplit_once('<'))
        {
            Some((name, place)) => (name.trim(), place.trim()),
            None => ("", line),
        };
        if !fits(place) {
            return Err(format!(
                "'{what}' should be an address such as ada@example.com or Ada <ada@example.com>, got {}",
                shown(text)
            ));
        }
        let quoted = name
            .strip_prefix('"')
            .and_then(|name| name.strip_suffix('"'));
        let name = match quoted {
            Some(inside) => unescaped(inside),
            None => name.to_string(),
        };
        Ok(Address {
            name,
            place: place.to_string(),
        })
    }

    pub fn written(&self) -> String {
        let atoms = |c: char| c.is_ascii_alphanumeric() || " !#$%&'*+-/=?^_`{|}~".contains(c);
        if self.name.is_empty() {
            self.place.clone()
        } else if must_encode(&self.name) {
            format!("{}\r\n <{}>", words(&self.name), self.place)
        } else if self.name.chars().all(atoms) {
            format!("{} <{}>", self.name, self.place)
        } else {
            format!("{} <{}>", quoted(&self.name), self.place)
        }
    }
}

fn unescaped(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    out
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn must_encode(text: &str) -> bool {
    !text.is_ascii() || text.contains("=?") || text.split(' ').any(|word| word.len() > WIDTH - 16)
}

fn words(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut at = rest.len().min(WORD);
        while !rest.is_char_boundary(at) {
            at -= 1;
        }
        if !out.is_empty() {
            out.push_str("\r\n ");
        }
        let _ = write!(out, "=?UTF-8?B?{}?=", base64(&rest.as_bytes()[..at]));
        rest = &rest[at..];
    }
    out
}

pub fn unstructured(name: &str, text: &str) -> String {
    if must_encode(text) {
        return words(text);
    }
    let mut out = String::new();
    let mut width = name.len() + 2;
    for (at, word) in text.split(' ').enumerate() {
        if at > 0 {
            if width + 1 + word.len() > WIDTH && !word.is_empty() {
                out.push_str("\r\n");
                width = 0;
            }
            out.push(' ');
            width += 1;
        }
        out.push_str(word);
        width += word.len();
    }
    out
}

fn wrapped(data: &[u8]) -> String {
    let text = base64(data);
    let mut out = String::with_capacity(text.len() + text.len() / WIDTH * 2 + 2);
    for line in text.as_bytes().chunks(WIDTH) {
        out.extend(line.iter().map(|byte| *byte as char));
        out.push_str("\r\n");
    }
    out
}

fn quoted_printable(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line).as_bytes();
        let mut width = 0;
        for (at, byte) in line.iter().enumerate() {
            let last = at + 1 == line.len();
            let plain = match byte {
                b' ' | b'\t' => !last,
                b'=' => false,
                b'.' => width > 0,
                byte => byte.is_ascii_graphic(),
            };
            let size = if plain { 1 } else { 3 };
            let room = if last { WIDTH } else { WIDTH - 1 };
            if width + size > room {
                out.push_str("=\r\n");
                width = 0;
            }
            if plain && !(*byte == b'.' && width == 0) {
                out.push(*byte as char);
                width += 1;
            } else {
                let _ = write!(out, "={byte:02X}");
                width += 3;
            }
        }
        out.push_str("\r\n");
    }
    out
}

fn body(kind: &str, text: &str) -> String {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let foreign = text.bytes().filter(|byte| !byte.is_ascii()).count();
    if foreign * 6 > text.len() {
        let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        return format!(
            "Content-Type: {kind}; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}",
            wrapped(text.as_bytes())
        );
    }
    format!(
        "Content-Type: {kind}; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n{}",
        quoted_printable(text)
    )
}

fn several(kind: &str, boundary: &str, parts: &[String]) -> String {
    let mut out =
        format!("Content-Type: multipart/{kind};\r\n boundary=\"=_khipu_{boundary}\"\r\n\r\n");
    for part in parts {
        let _ = write!(out, "--=_khipu_{boundary}\r\n{part}\r\n");
    }
    let _ = write!(out, "--=_khipu_{boundary}--\r\n");
    out
}

impl Part {
    fn written(&self) -> String {
        let name = if self.name.is_ascii() {
            format!("filename={}", quoted(&self.name))
        } else {
            let mut name = "filename*=UTF-8''".to_string();
            for byte in self.name.bytes() {
                if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                    name.push(byte as char);
                } else {
                    let _ = write!(name, "%{byte:02X}");
                }
            }
            name
        };
        format!(
            "Content-Type: {}\r\nContent-Disposition: attachment;\r\n {name}\r\nContent-Transfer-Encoding: base64\r\n\r\n{}",
            self.kind,
            wrapped(&self.data)
        )
    }
}

impl Message {
    pub fn written(&self) -> String {
        let mut out = String::new();
        for (name, value) in &self.headers {
            let _ = write!(out, "{name}: {value}\r\n");
        }
        out.push_str("MIME-Version: 1.0\r\n");
        let main = match (&self.text, &self.html) {
            (Some(text), Some(html)) => several(
                "alternative",
                "either",
                &[body("text/plain", text), body("text/html", html)],
            ),
            (None, Some(html)) => body("text/html", html),
            (text, None) => body("text/plain", text.as_deref().unwrap_or_default()),
        };
        if self.parts.is_empty() {
            return out + &main;
        }
        let mut parts = vec![main];
        parts.extend(self.parts.iter().map(Part::written));
        out + &several("mixed", "all", &parts)
    }
}
