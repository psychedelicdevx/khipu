use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use crate::time::{civil, days};

const DAY: i64 = 86_400;
#[cfg(not(target_arch = "wasm32"))]
const FOLDERS: [&str; 4] = [
    "/usr/share/zoneinfo",
    "/usr/lib/zoneinfo",
    "/usr/share/lib/zoneinfo",
    "/etc/zoneinfo",
];
const LARGEST: u64 = 1 << 20;
const RECORDED: &str = "zone#";
pub const LOCAL: &str = "local";

#[derive(Clone, Debug, PartialEq)]
pub enum Zone {
    Fixed(i64),
    Table(Arc<Table>),
}

#[derive(Debug, PartialEq)]
pub struct Table {
    name: String,
    changes: Vec<(i64, usize)>,
    kinds: Vec<Kind>,
    rule: Option<Rule>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub offset: i64,
    pub short: String,
}

#[derive(Debug, PartialEq)]
struct Rule {
    standard: Kind,
    summer: Option<(Kind, Turn, Turn)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    day: On,
    time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    Weekday(i64, i64, i64),
    Day(i64),
    DayWithoutLeap(i64),
}

impl Zone {
    pub fn find(name: &str) -> Result<Zone, String> {
        if let Some(offset) = offset(name) {
            return Ok(Zone::Fixed(offset));
        }
        table(name).map(Zone::Table)
    }

    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Zone::Fixed(offset) => shown(*offset),
            Zone::Table(table) => table.name.clone(),
        }
    }

    #[must_use]
    pub fn at(&self, seconds: i64) -> Kind {
        match self {
            Zone::Fixed(offset) => Kind {
                offset: *offset,
                short: shown(*offset),
            },
            Zone::Table(table) => table.at(seconds).clone(),
        }
    }

    #[must_use]
    pub fn moment(&self, wall: i64, like: Option<i64>) -> i64 {
        let before = self.at(wall - DAY).offset;
        let after = self.at(wall + DAY).offset;
        let fits = |offset: &i64| self.at(wall - offset).offset == *offset;
        let mut offsets = like.into_iter().chain([before, after]);
        wall - offsets.find(fits).unwrap_or(before)
    }
}

impl Table {
    fn at(&self, seconds: i64) -> &Kind {
        let after = self.changes.partition_point(|(from, _)| *from <= seconds);
        match &self.rule {
            Some(rule) if after == self.changes.len() => rule.at(seconds),
            _ => &self.kinds[after.checked_sub(1).map_or(0, |last| self.changes[last].1)],
        }
    }
}

impl Rule {
    fn at(&self, seconds: i64) -> &Kind {
        let Some((summer, from, until)) = &self.summer else {
            return &self.standard;
        };
        let (year, ..) = civil((seconds + self.standard.offset).div_euclid(DAY));
        let begins = from.wall(year) - self.standard.offset;
        let ends = until.wall(year) - summer.offset;
        let inside = if begins < ends {
            (begins..ends).contains(&seconds)
        } else {
            !(ends..begins).contains(&seconds)
        };
        if inside { summer } else { &self.standard }
    }
}

impl Turn {
    fn wall(self, year: i64) -> i64 {
        let first = days(year, 1, 1);
        let day = match self.day {
            On::Day(day) => first + day,
            On::DayWithoutLeap(day) => {
                let leap = days(year, 3, 1) - days(year, 2, 28) == 2;
                first + day - 1 + i64::from(leap && day >= 60)
            }
            On::Weekday(month, week, weekday) => {
                let begins = days(year, month, 1);
                let next = days(year + month / 12, month % 12 + 1, 1);
                let first = begins + (weekday - (begins + 4)).rem_euclid(7);
                let day = first + 7 * (week - 1);
                if day < next { day } else { day - 7 }
            }
        };
        day * DAY + self.time
    }
}

#[must_use]
pub fn shown(offset: i64) -> String {
    if offset == 0 {
        return "UTC".to_string();
    }
    clock(offset)
}

#[must_use]
pub fn clock(offset: i64) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let size = offset.abs();
    let (hours, minutes, seconds) = (size / 3600, size / 60 % 60, size % 60);
    if seconds == 0 {
        format!("{sign}{hours:02}:{minutes:02}")
    } else {
        format!("{sign}{hours:02}:{minutes:02}:{seconds:02}")
    }
}

fn offset(name: &str) -> Option<i64> {
    if matches!(name, "UTC" | "Z") {
        return Some(0);
    }
    let mut reader = Reader(name);
    let offset = reader.offset()?;
    reader.0.is_empty().then_some(offset)
}

pub struct Reader<'a>(pub &'a str);

impl<'a> Reader<'a> {
    pub fn eat(&mut self, text: &str) -> bool {
        let rest = self.0.strip_prefix(text);
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }

    pub fn number(&mut self, least: usize, most: usize) -> Option<i64> {
        let digits = self.0.bytes().take(most);
        let count = digits.take_while(u8::is_ascii_digit).count();
        if count < least {
            return None;
        }
        let (number, rest) = self.0.split_at(count);
        self.0 = rest;
        number.parse().ok()
    }

    pub fn offset(&mut self) -> Option<i64> {
        let sign = match self.0.as_bytes().first()? {
            b'+' => 1,
            b'-' => -1,
            _ => return None,
        };
        self.0 = &self.0[1..];
        let hours = self.number(2, 2)?;
        let mut minutes = 0;
        let mut seconds = 0;
        let colon = self.eat(":");
        if colon || self.0.starts_with(|c: char| c.is_ascii_digit()) {
            minutes = self.number(2, 2)?;
            if colon && self.eat(":") {
                seconds = self.number(2, 2)?;
            }
        }
        let fits = hours < 24 && minutes < 60 && seconds < 60;
        fits.then_some(sign * (hours * 3600 + minutes * 60 + seconds))
    }

    fn short(&mut self) -> Option<String> {
        let (name, rest) = if self.eat("<") {
            self.0.split_once('>')?
        } else {
            let end = self.0.find(|c: char| !c.is_ascii_alphabetic());
            self.0.split_at(end.unwrap_or(self.0.len()))
        };
        self.0 = rest;
        (3..=32).contains(&name.len()).then(|| name.to_string())
    }

    fn hours(&mut self) -> Option<i64> {
        let sign = if self.eat("-") {
            -1
        } else {
            self.eat("+");
            1
        };
        let mut total = self.number(1, 3)? * 3600;
        for unit in [60, 1] {
            if self.eat(":") {
                total += self.number(1, 2)? * unit;
            }
        }
        Some(sign * total)
    }

    fn turn(&mut self) -> Option<Turn> {
        let day = if self.eat("M") {
            let month = self.number(1, 2)?;
            let week = self.eat(".").then(|| self.number(1, 1))??;
            let weekday = self.eat(".").then(|| self.number(1, 1))??;
            let fits =
                (1..=12).contains(&month) && (1..=5).contains(&week) && (0..7).contains(&weekday);
            fits.then_some(On::Weekday(month, week, weekday))?
        } else if self.eat("J") {
            On::DayWithoutLeap(self.number(1, 3).filter(|day| (1..=365).contains(day))?)
        } else {
            On::Day(self.number(1, 3).filter(|day| *day <= 365)?)
        };
        let time = if self.eat("/") { self.hours()? } else { 7200 };
        Some(Turn { day, time })
    }

    fn rule(&mut self) -> Option<Rule> {
        let kind = |reader: &mut Self, usual: Option<i64>| {
            let short = reader.short()?;
            let given = !(reader.0.is_empty() || reader.0.starts_with(','));
            let offset = match usual {
                Some(usual) if !given => usual,
                _ => -reader.hours()?,
            };
            (offset.abs() < 7 * DAY).then_some(Kind { offset, short })
        };
        let standard = kind(self, None)?;
        if self.0.is_empty() {
            let summer = None;
            return Some(Rule { standard, summer });
        }
        let summer = kind(self, Some(standard.offset + 3600))?;
        let from = self.eat(",").then(|| self.turn())??;
        let until = self.eat(",").then(|| self.turn())??;
        self.0.is_empty().then_some(Rule {
            standard,
            summer: Some((summer, from, until)),
        })
    }
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn header(&mut self) -> Option<(u8, [usize; 6])> {
        let head = self.take(44)?;
        let count = |at: usize| {
            let bytes = head[20 + 4 * at..24 + 4 * at].try_into().ok()?;
            Some(u32::from_be_bytes(bytes) as usize)
        };
        let counts = [
            count(0)?,
            count(1)?,
            count(2)?,
            count(3)?,
            count(4)?,
            count(5)?,
        ];
        let small = counts.iter().all(|count| *count < LARGEST as usize);
        (head.starts_with(b"TZif") && small).then_some((head[4], counts))
    }
}

fn number(bytes: &[u8]) -> i64 {
    let first = bytes.first().map_or(0, |byte| i64::from(*byte as i8));
    let rest = bytes.iter().skip(1);
    rest.fold(first, |number, byte| number << 8 | i64::from(*byte))
}

pub fn read(name: &str, file: &[u8]) -> Option<Table> {
    let mut bytes = Bytes(file);
    let (version, mut counts) = bytes.header()?;
    let mut wide = 4;
    if version != 0 {
        let [universal, standard, leaps, changes, kinds, letters] = counts;
        bytes.take(changes * 5 + kinds * 6 + letters + leaps * 8 + standard + universal)?;
        counts = bytes.header()?.1;
        wide = 8;
    }
    let [universal, standard, leaps, changes, kinds, letters] = counts;
    let from = bytes.take(changes * wide)?;
    let which = bytes.take(changes)?;
    let table = bytes.take(kinds * 6)?;
    let letters = bytes.take(letters)?;
    bytes.take(leaps * (wide + 4) + standard + universal)?;
    let kinds = table
        .as_chunks::<6>()
        .0
        .iter()
        .map(|kind| {
            let short = letters.get(kind[5] as usize..)?;
            let short = short.split(|byte| *byte == 0).next()?;
            let offset = number(&kind[..4]);
            (offset.abs() < 7 * DAY).then_some(Kind {
                offset,
                short: String::from_utf8_lossy(short).into_owned(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let from = from.chunks_exact(wide).map(number);
    let changes: Vec<_> = from.zip(which.iter().map(|kind| *kind as usize)).collect();
    let sound = changes.iter().all(|(_, kind)| *kind < kinds.len()) && changes.is_sorted();
    let footer = std::str::from_utf8(bytes.0).ok()?.trim_matches('\n');
    let rule = if footer.is_empty() {
        None
    } else {
        Some(Reader(footer).rule()?)
    };
    (sound && leaps == 0 && !kinds.is_empty()).then(|| Table {
        name: name.to_string(),
        changes,
        kinds,
        rule,
    })
}

fn table(name: &str) -> Result<Arc<Table>, String> {
    static KEPT: Mutex<Option<HashMap<String, Arc<Table>>>> = Mutex::new(None);
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(table) = kept().as_ref().and_then(|kept| kept.get(name)) {
        return Ok(Arc::clone(table));
    }
    let table = Arc::new(load(name)?);
    kept()
        .get_or_insert_default()
        .insert(name.to_string(), Arc::clone(&table));
    Ok(table)
}

fn load(name: &str) -> Result<Table, String> {
    use crate::encoding::{base64, base64_decode};
    let (found, file) = crate::record::module(RECORDED.as_ref(), name, || {
        let (found, file) = files::find(name)?;
        Ok((found.into(), base64(&file)))
    })?;
    let found = found.display().to_string();
    let file = base64_decode(&file).unwrap_or_default();
    let table = if file.starts_with(b"TZif") {
        read(&found, &file)
    } else {
        rule_alone(&found, &file)
    };
    table.ok_or_else(|| format!("the time zone file of '{found}' cannot be read"))
}

fn rule_alone(name: &str, text: &[u8]) -> Option<Table> {
    let rule = Reader(std::str::from_utf8(text).ok()?).rule()?;
    Some(Table {
        name: name.to_string(),
        changes: Vec::new(),
        kinds: Vec::new(),
        rule: Some(rule),
    })
}

#[cfg(target_arch = "wasm32")]
mod files {
    pub fn find(name: &str) -> Result<(String, Vec<u8>), String> {
        Err(format!(
            "the time zone '{name}' is not available in the playground, which knows UTC and offsets such as +02:00"
        ))
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod files {
    use std::io::Read;
    use std::path::{Path, PathBuf};

    use super::{FOLDERS, LARGEST, LOCAL, Reader};

    pub fn find(name: &str) -> Result<(String, Vec<u8>), String> {
        if name == LOCAL {
            return local();
        }
        inside(&FOLDERS, name)
    }

    pub fn inside(folders: &[&str], name: &str) -> Result<(String, Vec<u8>), String> {
        let mut there = folders.iter().filter(|folder| Path::new(folder).is_dir());
        if there.clone().next().is_none() {
            return Err(format!(
                "no time zone '{name}', this system has none of the folders with time zones: {}; UTC and offsets such as +02:00 always work",
                folders.join(", ")
            ));
        }
        there
            .find_map(|folder| file(&exact(folder, name)?))
            .map(|file| (name.to_string(), file))
            .ok_or_else(|| {
                format!("no time zone '{name}', the names are like Europe/Zurich, UTC or +02:00")
            })
    }

    fn exact(folder: &str, name: &str) -> Option<PathBuf> {
        let mut path = PathBuf::from(folder);
        for part in name.split('/') {
            let mut held = std::fs::read_dir(&path).ok()?.flatten();
            held.find(|entry| entry.file_name() == part)?;
            path.push(part);
        }
        Some(path)
    }

    fn file(path: &Path) -> Option<Vec<u8>> {
        let mut file = Vec::new();
        let opened = std::fs::File::open(path).ok()?;
        opened.take(LARGEST).read_to_end(&mut file).ok()?;
        file.starts_with(b"TZif").then_some(file)
    }

    fn named(path: &Path) -> Option<String> {
        let path = path.to_str()?;
        let (_, name) = path.split_once("/zoneinfo/")?;
        find(name).ok().map(|(name, _)| name)
    }

    fn local() -> Result<(String, Vec<u8>), String> {
        let utc = || ("UTC".to_string(), b"UTC0".to_vec());
        if let Ok(given) = std::env::var("TZ") {
            let given = given.strip_prefix(':').unwrap_or(&given);
            if matches!(given, "" | "UTC" | "Z") {
                return Ok(utc());
            }
            if let Some(name) = named(Path::new(given)) {
                return find(&name);
            }
            if let Ok(found) = find(given) {
                return Ok(found);
            }
            if Reader(given).rule().is_some() {
                return Ok((LOCAL.to_string(), given.as_bytes().to_vec()));
            }
            return Err(format!(
                "the environment variable TZ names no time zone, it is '{given}'"
            ));
        }
        let place = Path::new("/etc/localtime");
        let Some(file) = file(place) else {
            return Ok(utc());
        };
        let name = place
            .canonicalize()
            .ok()
            .and_then(|path| named(&path))
            .or_else(|| named(&std::fs::read_link(place).ok()?));
        Ok((name.unwrap_or_else(|| LOCAL.to_string()), file))
    }
}

#[cfg(test)]
mod tests;
