use std::collections::HashMap;
use std::sync::OnceLock;

const LAST: u32 = char::MAX as u32;
const CASED_UNTIL: u32 = 0x1_f000;
const WORDS_UNTIL: u32 = 0x4_0000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Set(Vec<(u32, u32)>);

impl Set {
    pub fn of(ranges: &[(char, char)]) -> Set {
        let mut set = Set::default();
        for &(first, last) in ranges {
            set.0.push((first as u32, last as u32));
        }
        set.tidy();
        set
    }

    pub fn one(only: char) -> Set {
        Set(vec![(only as u32, only as u32)])
    }

    pub fn joined(sets: &[Set]) -> Set {
        let mut set = Set(sets.iter().flat_map(|set| &set.0).copied().collect());
        set.tidy();
        set
    }

    pub fn ranges(&self) -> &[(u32, u32)] {
        &self.0
    }

    pub fn only(&self) -> Option<char> {
        match self.0[..] {
            [(first, last)] if first == last => char::from_u32(first),
            _ => None,
        }
    }

    fn tidy(&mut self) {
        self.0.sort_unstable();
        let mut tidy: Vec<(u32, u32)> = Vec::with_capacity(self.0.len());
        for &(first, last) in &self.0 {
            match tidy.last_mut() {
                Some(before) if first <= before.1.saturating_add(1) => {
                    before.1 = before.1.max(last);
                }
                _ => tidy.push((first, last)),
            }
        }
        self.0 = tidy;
    }

    pub fn contains(&self, wanted: char) -> bool {
        let wanted = wanted as u32;
        let at = self.0.partition_point(|&(_, last)| last < wanted);
        self.0.get(at).is_some_and(|&(first, _)| first <= wanted)
    }

    #[must_use]
    pub fn negated(&self) -> Set {
        let mut gaps = Vec::with_capacity(self.0.len() + 1);
        let mut next = 0;
        for &(first, last) in &self.0 {
            if next < first {
                gaps.push((next, first - 1));
            }
            next = last + 1;
        }
        if next <= LAST {
            gaps.push((next, LAST));
        }
        Set(gaps)
    }

    #[must_use]
    pub fn any_case(&self) -> Set {
        let cases = cases();
        let mut all = self.clone();
        if let Some(only) = self.only() {
            all.0.extend(others(cases, only));
        } else {
            for &c in cases.keys() {
                if self.contains(c) {
                    all.0.extend(others(cases, c));
                }
            }
        }
        all.tidy();
        all
    }
}

fn others(cases: &HashMap<char, Vec<char>>, c: char) -> impl Iterator<Item = (u32, u32)> {
    let others = cases.get(&c).map_or(&[][..], Vec::as_slice);
    others.iter().map(|&other| (other as u32, other as u32))
}

fn only(mut chars: impl Iterator<Item = char>) -> Option<char> {
    let first = chars.next()?;
    chars.next().is_none().then_some(first)
}

fn cases() -> &'static HashMap<char, Vec<char>> {
    static CASES: OnceLock<HashMap<char, Vec<char>>> = OnceLock::new();
    CASES.get_or_init(|| {
        let mut families: HashMap<char, Vec<char>> = HashMap::new();
        for c in (0..CASED_UNTIL).filter_map(char::from_u32) {
            if c == 'ı' {
                continue;
            }
            let upper = only(c.to_uppercase()).unwrap_or(c);
            let folded = only(upper.to_lowercase()).unwrap_or(c);
            if folded != c || upper != c {
                families.entry(folded).or_default().push(c);
            }
        }
        let mut cases: HashMap<char, Vec<char>> = HashMap::new();
        for (folded, mut family) in families {
            if !family.contains(&folded) {
                family.push(folded);
            }
            for &c in &family {
                let others = family.iter().copied().filter(|&other| other != c);
                cases.entry(c).or_default().extend(others);
            }
        }
        cases
    })
}

pub fn digits() -> Set {
    Set::of(&[('0', '9')])
}

pub fn spaces() -> Set {
    static SPACES: OnceLock<Set> = OnceLock::new();
    SPACES.get_or_init(|| collect(char::is_whitespace)).clone()
}

pub fn words() -> Set {
    static WORDS: OnceLock<Set> = OnceLock::new();
    WORDS
        .get_or_init(|| collect(|c| c == '_' || c.is_alphanumeric()))
        .clone()
}

fn collect(holds: impl Fn(char) -> bool) -> Set {
    let chars = (0..WORDS_UNTIL).filter_map(char::from_u32);
    let mut set = Set::default();
    for c in chars.filter(|&c| holds(c)) {
        let c = c as u32;
        match set.0.last_mut() {
            Some((_, last)) if *last + 1 == c => *last = c,
            _ => set.0.push((c, c)),
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_joins_ranges_that_touch_and_knows_what_is_outside() {
        let set = Set::of(&[('d', 'f'), ('a', 'c'), ('x', 'x'), ('e', 'g')]);
        assert_eq!(set.ranges(), [(97, 103), (120, 120)]);
        assert!(set.contains('g') && !set.contains('h') && set.contains('x'));
        let outside = set.negated();
        assert!(!outside.contains('a') && outside.contains('h') && outside.contains('\u{10ffff}'));
        assert_eq!(outside.negated(), set);
        assert_eq!(Set::default().negated().negated(), Set::default());
    }

    #[test]
    fn case_goes_by_simple_folding() {
        let family = |c: char| {
            let set = Set::one(c).any_case();
            set.ranges()
                .iter()
                .flat_map(|&(first, last)| first..=last)
                .filter_map(char::from_u32)
                .collect::<String>()
        };
        assert_eq!(family('a'), "Aa");
        assert_eq!(family('K'), "Kk\u{212a}");
        assert_eq!(family('ſ'), "Ssſ");
        assert_eq!(family('σ'), "Σςσ");
        assert_eq!(family('ß'), "ßẞ");
        assert_eq!(family('ǅ'), "Ǆǅǆ");
        assert_eq!(family('i'), "Ii");
        assert_eq!(family('ı'), "ı");
        assert_eq!(family('İ'), "İ");
        assert_eq!(family('5'), "5");
        let range = Set::of(&[('a', 'z')]).any_case();
        assert!(range.contains('Q') && range.contains('\u{212a}') && !range.contains('['));
    }

    #[test]
    fn nothing_with_case_or_of_a_word_lies_beyond_the_tables() {
        for c in (CASED_UNTIL..=LAST).filter_map(char::from_u32) {
            assert!(
                c.to_uppercase().eq([c]) && c.to_lowercase().eq([c]),
                "{c:?}"
            );
        }
        for c in (WORDS_UNTIL..=LAST).filter_map(char::from_u32) {
            assert!(!c.is_alphanumeric() && !c.is_whitespace(), "{c:?}");
        }
    }
}
