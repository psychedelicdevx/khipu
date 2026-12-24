use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Other,
    Return,
    Line,
    Control,
    Extend,
    Linker,
    NonJoiner,
    Joiner,
    Spacing,
    Prepend,
    Flag,
    Picture,
    Consonant,
    L,
    V,
    T,
    Lv,
    Lvt,
}

struct Range {
    start: u32,
    end: u32,
    kind: Kind,
}

static RANGES: LazyLock<Vec<Range>> = LazyLock::new(|| {
    include_str!("graphemes.txt")
        .split_whitespace()
        .filter_map(|range| {
            let (codes, kind) = range.split_at(range.len() - 1);
            let (start, end) = codes.split_once('-').unwrap_or((codes, codes));
            Some(Range {
                start: u32::from_str_radix(start, 16).ok()?,
                end: u32::from_str_radix(end, 16).ok()?,
                kind: match kind {
                    "C" => Kind::Control,
                    "E" => Kind::Extend,
                    "N" => Kind::Linker,
                    "J" => Kind::NonJoiner,
                    "Z" => Kind::Joiner,
                    "S" => Kind::Spacing,
                    "P" => Kind::Prepend,
                    "R" => Kind::Flag,
                    "X" => Kind::Picture,
                    "K" => Kind::Consonant,
                    "L" => Kind::L,
                    "V" => Kind::V,
                    "T" => Kind::T,
                    _ => return None,
                },
            })
        })
        .collect()
});

fn kind(c: char) -> Kind {
    let code = u32::from(c);
    match code {
        0x0d => return Kind::Return,
        0x0a => return Kind::Line,
        0..0x20 | 0x7f => return Kind::Control,
        0x20..0x7f => return Kind::Other,
        0xac00..=0xd7a3 if (code - 0xac00) % 28 == 0 => return Kind::Lv,
        0xac00..=0xd7a3 => return Kind::Lvt,
        _ => {}
    }
    let at = RANGES.partition_point(|range| range.end < code);
    RANGES
        .get(at)
        .filter(|range| range.start <= code)
        .map_or(Kind::Other, |range| range.kind)
}

fn extends(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Extend | Kind::Linker | Kind::NonJoiner | Kind::Joiner
    )
}

pub fn combining(c: char) -> bool {
    extends(kind(c))
}

#[derive(Default)]
struct Before {
    flags: usize,
    picture: bool,
    consonant: bool,
    linked: bool,
}

impl Before {
    fn joins(&self, last: Kind, next: Kind) -> bool {
        match (last, next) {
            (Kind::Return, Kind::Line) => true,
            (Kind::Return | Kind::Line | Kind::Control, _)
            | (_, Kind::Return | Kind::Line | Kind::Control) => false,
            (Kind::L, Kind::L | Kind::V | Kind::Lv | Kind::Lvt)
            | (Kind::Lv | Kind::V, Kind::V | Kind::T)
            | (Kind::Lvt | Kind::T, Kind::T)
            | (Kind::Prepend, _)
            | (_, Kind::Spacing) => true,
            (_, next) if extends(next) => true,
            (Kind::Joiner, Kind::Picture) => self.picture,
            (_, Kind::Consonant) => self.consonant && self.linked,
            (Kind::Flag, Kind::Flag) => self.flags % 2 == 1,
            _ => false,
        }
    }

    fn see(&mut self, last: Option<Kind>, next: Kind) {
        self.flags = if next == Kind::Flag {
            self.flags + 1
        } else {
            0
        };
        self.picture =
            next == Kind::Picture || self.picture && extends(next) && last != Some(Kind::Joiner);
        match next {
            Kind::Consonant => (self.consonant, self.linked) = (true, false),
            Kind::Linker => self.linked = true,
            Kind::Extend | Kind::Joiner => {}
            _ => self.consonant = false,
        }
    }
}

pub fn graphemes(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut before = Before::default();
    let mut start = 0;
    let mut last = None;
    for (at, c) in text.char_indices() {
        let next = kind(c);
        if let Some(last) = last
            && !before.joins(last, next)
        {
            found.push(&text[start..at]);
            start = at;
        }
        before.see(last, next);
        last = Some(next);
    }
    if start < text.len() {
        found.push(&text[start..]);
    }
    found
}
