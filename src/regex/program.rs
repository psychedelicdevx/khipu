use std::collections::HashMap;

use crate::regex::charset::{self, Set};
use crate::regex::parser::{Look, Node, Pattern, Repeat};

const MOST_STEPS: usize = 10_000;
const MOST_CELLS: usize = 2_000_000;
const LOW: usize = 0x800;

pub const WORD: u8 = 1;
pub const LINE: u8 = 2;
pub const EDGE: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Char(u32, u32),
    Look(Look),
    Save(u32),
    Split(u32, u32),
    Jump(u32),
    Match,
}

#[derive(Debug)]
pub struct Program {
    pub steps: Vec<Step>,
    pub search: u32,
    pub slots: usize,
}

#[derive(Debug, PartialEq)]
pub struct TooLarge;

struct Compiler<'a> {
    steps: Vec<Step>,
    sets: &'a mut Vec<Set>,
    known: &'a mut HashMap<Set, u32>,
    backward: bool,
    left: usize,
}

impl Program {
    fn of(
        pattern: &Pattern,
        sets: &mut Vec<Set>,
        known: &mut HashMap<Set, u32>,
        backward: bool,
    ) -> Result<Program, TooLarge> {
        let mut compiler = Compiler {
            steps: Vec::new(),
            sets,
            known,
            backward,
            left: MOST_STEPS,
        };
        compiler.node(&pattern.node)?;
        compiler.push(Step::Match);
        let search = compiler.steps.len() as u32;
        let any = compiler.set(&Set::default().negated());
        compiler.push(Step::Split(0, search + 1));
        compiler.push(Step::Char(any, search));
        let slots = pattern.names.len() * 2;
        if compiler.steps.len() * slots > MOST_CELLS {
            return Err(TooLarge);
        }
        Ok(Program {
            steps: compiler.steps,
            search,
            slots,
        })
    }
}

impl Compiler<'_> {
    fn push(&mut self, step: Step) -> usize {
        self.steps.push(step);
        self.steps.len() - 1
    }

    fn set(&mut self, set: &Set) -> u32 {
        if let Some(&at) = self.known.get(set) {
            return at;
        }
        let at = self.sets.len() as u32;
        self.sets.push(set.clone());
        self.known.insert(set.clone(), at);
        at
    }

    fn split(&mut self, greedy: bool) -> usize {
        let next = self.steps.len() as u32 + 1;
        self.push(if greedy {
            Step::Split(next, u32::MAX)
        } else {
            Step::Split(u32::MAX, next)
        })
    }

    fn land(&mut self, split: usize) {
        let here = self.steps.len() as u32;
        if let Step::Split(first, second) = &mut self.steps[split] {
            let open = if *first == u32::MAX { first } else { second };
            *open = here;
        }
    }

    fn node(&mut self, node: &Node) -> Result<(), TooLarge> {
        self.left = self.left.checked_sub(1).ok_or(TooLarge)?;
        match node {
            Node::Empty => {}
            Node::Chars(set) => {
                let set = self.set(set);
                let next = self.steps.len() as u32 + 1;
                self.push(Step::Char(set, next));
            }
            Node::Look(look) => {
                self.push(Step::Look(*look));
            }
            Node::Group(_, node) if self.backward => self.node(node)?,
            Node::Group(index, node) => {
                self.push(Step::Save(*index as u32 * 2));
                self.node(node)?;
                self.push(Step::Save(*index as u32 * 2 + 1));
            }
            Node::Concat(nodes) if self.backward => {
                nodes.iter().rev().try_for_each(|node| self.node(node))?;
            }
            Node::Concat(nodes) => nodes.iter().try_for_each(|node| self.node(node))?,
            Node::Either(nodes) => {
                let mut ends = Vec::new();
                for (at, node) in nodes.iter().enumerate() {
                    if at + 1 == nodes.len() {
                        self.node(node)?;
                        break;
                    }
                    let split = self.split(true);
                    self.node(node)?;
                    ends.push(self.push(Step::Jump(0)));
                    self.land(split);
                }
                let here = self.steps.len() as u32;
                for end in ends {
                    self.steps[end] = Step::Jump(here);
                }
            }
            Node::Repeat(repeat) => self.repeat(repeat)?,
        }
        Ok(())
    }

    fn once_more_after_a_character(&mut self, node: &Node, start: u32) -> Result<usize, TooLarge> {
        let empty = self.push(Step::Jump(0));
        let offset = self.steps.len() as u32 - start;
        for step in &mut self.steps[start as usize..empty] {
            if let Step::Char(_, next) = step {
                *next += offset;
            }
        }
        self.node(node)?;
        Ok(empty)
    }

    fn repeat(&mut self, repeat: &Repeat) -> Result<(), TooLarge> {
        let Repeat {
            node, min, greedy, ..
        } = repeat;
        match repeat.max {
            None if *min == 0 && !repeat.may_be_empty => {
                let split = self.split(*greedy);
                self.node(node)?;
                self.push(Step::Jump(split as u32));
                self.land(split);
            }
            None => {
                let skip = (*min == 0).then(|| self.split(*greedy));
                for _ in 1..*min {
                    self.node(node)?;
                }
                let start = self.steps.len() as u32;
                self.node(node)?;
                let empty = match repeat.may_be_empty {
                    true => Some(self.once_more_after_a_character(node, start)?),
                    false => None,
                };
                let next = self.steps.len() as u32 + 1;
                self.push(if *greedy {
                    Step::Split(start, next)
                } else {
                    Step::Split(next, start)
                });
                if let Some(empty) = empty {
                    self.steps[empty] = Step::Jump(next);
                }
                if let Some(skip) = skip {
                    self.land(skip);
                }
            }
            Some(max) => {
                for _ in 0..*min {
                    self.node(node)?;
                }
                let mut splits = Vec::new();
                for _ in *min..max {
                    splits.push(self.split(*greedy));
                    self.node(node)?;
                }
                for split in splits {
                    self.land(split);
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct Classes {
    low: Vec<u16>,
    starts: Vec<u32>,
    ids: Vec<u16>,
    members: Vec<u64>,
    words: usize,
    pub kinds: Vec<u8>,
}

impl Classes {
    fn of(sets: &[Set]) -> Result<Classes, TooLarge> {
        let mut starts: Vec<u32> = vec![0];
        for set in sets {
            for &(first, last) in set.ranges() {
                starts.extend([first, last + 1]);
            }
        }
        starts.sort_unstable();
        starts.dedup();
        let words = sets.len().div_ceil(64);
        let mut held = vec![0_u64; starts.len() * words];
        for (index, set) in sets.iter().enumerate() {
            for &(first, last) in set.ranges() {
                let from = starts.partition_point(|&start| start < first);
                for at in (from..starts.len()).take_while(|&at| starts[at] <= last) {
                    held[at * words + index / 64] |= 1 << (index % 64);
                }
            }
        }
        let mut known: HashMap<&[u64], u16> = HashMap::new();
        let mut members = Vec::new();
        let mut ids = Vec::with_capacity(starts.len());
        for signature in held.chunks(words) {
            let next = u16::try_from(known.len()).map_err(|_| TooLarge)?;
            ids.push(*known.entry(signature).or_insert_with(|| {
                members.extend_from_slice(signature);
                next
            }));
        }
        let mut classes = Classes {
            low: Vec::new(),
            starts,
            ids,
            words,
            kinds: Vec::new(),
            members,
        };
        classes.low = (0..LOW as u32).map(|c| classes.find(c)).collect();
        Ok(classes)
    }

    fn find(&self, c: u32) -> u16 {
        self.ids[self.starts.partition_point(|&start| start <= c) - 1]
    }

    #[inline]
    pub fn class(&self, c: char) -> u16 {
        match self.low.get(c as usize) {
            Some(&class) => class,
            None => self.find(c as u32),
        }
    }

    #[inline]
    pub fn holds(&self, set: u32, class: u16) -> bool {
        let word = self.members[class as usize * self.words + set as usize / 64];
        word >> (set % 64) & 1 == 1
    }

    pub fn len(&self) -> usize {
        self.members.len() / self.words
    }

    #[inline]
    pub fn before(&self, text: &str, at: usize) -> u8 {
        match text[..at].chars().next_back() {
            Some(c) => self.kinds[self.class(c) as usize],
            None => EDGE,
        }
    }

    #[inline]
    pub fn after(&self, text: &str, at: usize) -> u8 {
        match text[at..].chars().next() {
            Some(c) => self.kinds[self.class(c) as usize],
            None => EDGE,
        }
    }
}

#[inline]
pub fn holds(look: Look, before: u8, after: u8) -> bool {
    match look {
        Look::Start => before & EDGE != 0,
        Look::End => after & EDGE != 0,
        Look::LineStart => before & (EDGE | LINE) != 0,
        Look::LineEnd => after & (EDGE | LINE) != 0,
        Look::Word => (before ^ after) & WORD != 0,
        Look::NotWord => (before ^ after) & WORD == 0,
    }
}

#[derive(Debug)]
pub struct Programs {
    pub forward: Program,
    pub classes: Classes,
}

pub fn compile(pattern: &Pattern) -> Result<Programs, TooLarge> {
    let mut sets = Vec::new();
    let mut known = HashMap::new();
    let forward = Program::of(pattern, &mut sets, &mut known, false)?;
    let looks = |wanted: [Look; 2]| {
        let mut steps = forward.steps.iter();
        steps.any(|step| matches!(step, Step::Look(look) if wanted.contains(look)))
    };
    let mut told = Vec::new();
    for (wanted, set, kind) in [
        ([Look::Word, Look::NotWord], charset::words(), WORD),
        ([Look::LineStart, Look::LineEnd], Set::one('\n'), LINE),
    ] {
        if looks(wanted) {
            told.push((sets.len() as u32, kind));
            sets.push(set);
        }
    }
    let mut classes = Classes::of(&sets)?;
    classes.kinds = (0..classes.len() as u16)
        .map(|class| {
            let told = told.iter().filter(|(set, _)| classes.holds(*set, class));
            told.fold(0, |kinds, (_, kind)| kinds | kind)
        })
        .collect();
    Ok(Programs { forward, classes })
}
