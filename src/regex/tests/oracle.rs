use super::*;
use crate::regex::parser::{Node, Repeat, parse};
use crate::regex::program::{EDGE, LINE, WORD, holds};

struct Oracle<'a> {
    text: &'a [char],
    fuel: usize,
}

type Then<'a> = &'a mut dyn FnMut(&mut Oracle, usize, &mut Slots) -> bool;

impl Oracle<'_> {
    fn kinds(&self, at: Option<usize>) -> u8 {
        match at.and_then(|at| self.text.get(at)) {
            None => EDGE,
            Some('\n') => LINE,
            Some(c) if c.is_alphanumeric() || *c == '_' => WORD,
            Some(_) => 0,
        }
    }

    fn node(&mut self, node: &Node, at: usize, slots: &mut Slots, then: Then) -> bool {
        if self.fuel == 0 {
            return true;
        }
        self.fuel -= 1;
        match node {
            Node::Empty => then(self, at, slots),
            Node::Chars(set) => {
                self.text.get(at).is_some_and(|&c| set.contains(c)) && then(self, at + 1, slots)
            }
            Node::Look(look) => {
                holds(*look, self.kinds(at.checked_sub(1)), self.kinds(Some(at)))
                    && then(self, at, slots)
            }
            Node::Group(index, inner) => {
                let (index, old) = (index * 2, slots.clone());
                slots[index] = at;
                let done = self.node(inner, at, slots, &mut |oracle, end, slots| {
                    let old = std::mem::replace(&mut slots[index + 1], end);
                    let done = then(oracle, end, slots);
                    if !done {
                        slots[index + 1] = old;
                    }
                    done
                });
                if !done {
                    *slots = old;
                }
                done
            }
            Node::Concat(nodes) => self.concat(nodes, at, slots, then),
            Node::Either(nodes) => nodes.iter().any(|node| self.node(node, at, slots, then)),
            Node::Repeat(repeat) => self.repeat(repeat, 0, at, slots, then),
        }
    }

    fn concat(&mut self, nodes: &[Node], at: usize, slots: &mut Slots, then: Then) -> bool {
        match nodes.split_first() {
            None => then(self, at, slots),
            Some((first, rest)) => self.node(first, at, slots, &mut |oracle, at, slots| {
                oracle.concat(rest, at, slots, then)
            }),
        }
    }

    fn repeat(
        &mut self,
        repeat: &Repeat,
        done: u32,
        at: usize,
        slots: &mut Slots,
        then: Then,
    ) -> bool {
        let again = |oracle: &mut Oracle, slots: &mut Slots, then: Then| {
            oracle.node(
                &repeat.node,
                at,
                slots,
                &mut |oracle, end, slots| match repeat.max.is_none()
                    && end == at
                    && done + 1 >= repeat.min
                {
                    true => then(oracle, end, slots),
                    false => oracle.repeat(repeat, done + 1, end, slots, then),
                },
            )
        };
        if done < repeat.min {
            return again(self, slots, then);
        }
        if repeat.max.is_some_and(|max| done >= max) {
            return then(self, at, slots);
        }
        repeat.greedy && again(self, slots, then)
            || then(self, at, slots)
            || !repeat.greedy && again(self, slots, then)
    }
}

fn expected(pattern: &str, text: &str) -> Option<String> {
    let parsed = parse(pattern).unwrap();
    let chars: Vec<char> = text.chars().collect();
    let mut oracle = Oracle {
        text: &chars,
        fuel: 20_000,
    };
    for start in 0..=chars.len() {
        let mut slots = vec![NOWHERE; parsed.names.len() * 2];
        slots[0] = start;
        let matched = oracle.node(&parsed.node, start, &mut slots, &mut |_, end, slots| {
            slots[1] = end;
            true
        });
        if oracle.fuel == 0 {
            return None;
        }
        if matched {
            let shown = slots.chunks(2).map(|slot| match slot[1] {
                NOWHERE => "-".to_string(),
                end => format!("{}:{end}", slot[0]),
            });
            return Some(shown.collect::<Vec<_>>().join(" "));
        }
    }
    Some("none".to_string())
}

pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % sides
    }

    fn pick(&mut self, from: &[&str]) -> String {
        from[self.roll(from.len())].to_string()
    }

    pub fn pattern(&mut self, depth: usize) -> String {
        let atom = |dice: &mut Dice| {
            dice.pick(&[
                "a", "b", "a", "b", "é", ".", "[ab]", "[^a]", "\\w", "(?i:A)", "\\n",
            ])
        };
        if depth == 4 && self.roll(3) == 0 {
            return self.pick(&["a", "ab", "aé", "(a)b"]) + &self.pattern(3);
        }
        if depth == 0 {
            return atom(self);
        }
        match self.roll(12) {
            0 | 1 => atom(self),
            2..=4 => self.pattern(depth - 1) + &self.pattern(depth - 1),
            5 | 6 => {
                let count = self.pick(&[
                    "*", "+", "?", "*?", "+?", "??", "{2}", "{1,2}", "{2,}", "{0,2}?", "{0}",
                ]);
                format!("(?:{}){count}", self.pattern(depth - 1))
            }
            7 | 8 => format!("({})", self.pattern(depth - 1)),
            9 => format!(
                "(?:{}|{})",
                self.pattern(depth - 1),
                self.pattern(depth - 1)
            ),
            10 => format!("(?:{}|)", self.pattern(depth - 1)),
            _ => self.pick(&["^", "$", "\\b", "\\B", "(?m:^)", "(?m:$)", ""]),
        }
    }

    pub fn text(&mut self, longest: usize) -> String {
        (0..self.roll(longest + 1))
            .map(|_| self.pick(&["a", "b", "a", "b", "é", "-", "\n", "A"]))
            .collect()
    }
}

#[test]
fn agrees_with_a_matcher_that_tries_everything() {
    let mut compared = 0;
    for seed in 0..12_000 {
        let mut dice = Dice::new(seed);
        let pattern = dice.pattern(4);
        let regex = made(&pattern);
        for _ in 0..4 {
            let text = dice.text(6);
            if let Some(expected) = expected(&pattern, &text) {
                assert_eq!(found(&regex, &text), expected, "{pattern:?} on {text:?}");
                compared += 1;
            }
        }
    }
    assert!(compared > 40_000, "only {compared} were compared");
}
