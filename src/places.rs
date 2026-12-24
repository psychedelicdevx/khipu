use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::value::charge;

const STEP: usize = 64;
const TEXTS: usize = 4;

pub struct Places {
    text: Weak<String>,
    count: Option<usize>,
    starts: Vec<usize>,
}

impl Places {
    const NONE: Places = Places {
        text: Weak::new(),
        count: None,
        starts: Vec::new(),
    };

    fn of(&self, text: &Rc<String>) -> bool {
        std::ptr::eq(self.text.as_ptr(), Rc::as_ptr(text))
    }

    pub fn grown(mut self, text: &Rc<String>, more: &str) {
        self.count = self.count.map(|count| count + more.chars().count());
        self.text = Rc::downgrade(text);
        KNOWN.with_borrow_mut(|known| {
            known.rotate_right(1);
            known[0] = self;
        });
    }
}

thread_local! {
    static KNOWN: RefCell<[Places; TEXTS]> = const { RefCell::new([Places::NONE; TEXTS]) };
}

pub fn forget() {
    KNOWN.set([Places::NONE; TEXTS]);
}

#[inline]
pub fn take(text: &Rc<String>) -> Option<Places> {
    if Rc::weak_count(text) == 0 || Rc::strong_count(text) > 1 {
        return None;
    }
    KNOWN.with_borrow_mut(|known| {
        let at = known.iter().position(|places| places.of(text))?;
        known[at..].rotate_left(1);
        let mut taken = std::mem::replace(&mut known[TEXTS - 1], Places::NONE);
        taken.text = Weak::new();
        Some(taken)
    })
}

fn known<T>(text: &Rc<String>, ask: impl FnOnce(&mut Places) -> T) -> T {
    KNOWN.with_borrow_mut(|known| {
        match known.iter().position(|places| places.of(text)) {
            Some(0) => {}
            Some(at) => known[..=at].rotate_right(1),
            None => {
                known.rotate_right(1);
                known[0] = Places {
                    text: Rc::downgrade(text),
                    ..Places::NONE
                };
            }
        }
        ask(&mut known[0])
    })
}

pub fn count(text: &Rc<String>) -> usize {
    let counted = || {
        charge(text.len());
        text.chars().count()
    };
    if text.len() <= STEP {
        return counted();
    }
    known(text, |places| *places.count.get_or_insert_with(counted))
}

pub fn char_at(text: &Rc<String>, at: usize) -> Option<char> {
    if at < STEP {
        return text.chars().nth(at);
    }
    text[byte_of(text, at)..].chars().next()
}

pub fn byte_of(text: &Rc<String>, at: usize) -> usize {
    if at < STEP {
        return walk(text, 0, at);
    }
    if at >= text.len() {
        return text.len();
    }
    known(text, |places| {
        if places.count == Some(text.len()) {
            return at;
        }
        while places.starts.len() < at / STEP {
            let from = places.starts.last().copied().unwrap_or(0);
            let next = walk(text, from, STEP);
            charge(next - from);
            if next == text.len() {
                return next;
            }
            places.starts.push(next);
        }
        walk(text, places.starts[at / STEP - 1], at % STEP)
    })
}

fn walk(text: &str, from: usize, chars: usize) -> usize {
    let mut rest = text[from..].chars();
    if chars > 0 {
        rest.nth(chars - 1);
    }
    text.len() - rest.as_str().len()
}

#[cfg(test)]
mod tests;
