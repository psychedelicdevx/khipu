use crate::regex::program::{Classes, Program, Step, holds};
use crate::value::charge;

pub const NOWHERE: usize = usize::MAX;

struct Threads {
    order: Vec<u32>,
    seen: Vec<bool>,
    slots: Vec<usize>,
}

pub enum Todo {
    Step(u32),
    Restore(usize, usize),
}

struct Machine<'a> {
    program: &'a Program,
    todo: Vec<Todo>,
    slots: Vec<usize>,
}

impl Threads {
    fn new(program: &Program) -> Threads {
        let steps = program.steps.len();
        Threads {
            order: Vec::new(),
            seen: vec![false; steps],
            slots: vec![NOWHERE; steps * program.slots],
        }
    }

    fn clear(&mut self) {
        self.order.clear();
        self.seen.fill(false);
    }
}

impl Machine<'_> {
    fn add(&mut self, threads: &mut Threads, from: u32, at: usize, (before, after): (u8, u8)) {
        let width = self.slots.len();
        self.todo.push(Todo::Step(from));
        while let Some(todo) = self.todo.pop() {
            let mut step = match todo {
                Todo::Step(step) => step,
                Todo::Restore(slot, old) => {
                    self.slots[slot] = old;
                    continue;
                }
            };
            while !std::mem::replace(&mut threads.seen[step as usize], true) {
                match self.program.steps[step as usize] {
                    Step::Jump(to) => step = to,
                    Step::Split(first, second) => {
                        self.todo.push(Todo::Step(second));
                        step = first;
                    }
                    Step::Look(look) if holds(look, before, after) => step += 1,
                    Step::Look(_) => break,
                    Step::Save(slot) => {
                        let slot = slot as usize;
                        self.todo.push(Todo::Restore(slot, self.slots[slot]));
                        self.slots[slot] = at;
                        step += 1;
                    }
                    Step::Char(..) | Step::Match => {
                        threads.order.push(step);
                        let row = step as usize * width;
                        threads.slots[row..row + width].copy_from_slice(&self.slots);
                        break;
                    }
                }
            }
        }
    }
}

pub fn run(
    program: &Program,
    classes: &Classes,
    text: &str,
    start: usize,
    first: &str,
) -> (Option<Vec<usize>>, usize) {
    let width = program.slots;
    let mut machine = Machine {
        program,
        todo: Vec::new(),
        slots: vec![NOWHERE; width],
    };
    let (mut now, mut next) = (Threads::new(program), Threads::new(program));
    let mut found = None;
    let mut work = 0;
    let mut at = start;
    let mut chars = text[start..].chars();
    let kinds = (classes.before(text, at), classes.after(text, at));
    machine.slots[0] = at;
    machine.add(&mut now, program.search, at, kinds);
    while let Some(&oldest) = now.order.first() {
        if !first.is_empty() && now.slots[oldest as usize * width] == at {
            let Some(ahead) = text[at..].find(first) else {
                charge(text.len() - at);
                at = text.len();
                break;
            };
            if ahead > 0 {
                work += ahead;
                at += ahead;
                chars = text[at..].chars();
                now.clear();
                machine.slots.fill(NOWHERE);
                machine.slots[0] = at;
                let kinds = (classes.before(text, at), classes.after(text, at));
                machine.add(&mut now, program.search, at, kinds);
            }
        }
        let c = chars.next();
        let class = c.map(|c| classes.class(c));
        let end = at + c.map_or(0, char::len_utf8);
        let before = class.map_or(0, |class| classes.kinds[class as usize]);
        let kinds = (before, classes.after(text, end));
        next.clear();
        work += now.order.len();
        for &step in &now.order {
            let row = step as usize * width;
            let slots = &now.slots[row..row + width];
            match program.steps[step as usize] {
                Step::Match => {
                    let mut slots = slots.to_vec();
                    slots[1] = at;
                    found = Some(slots);
                    break;
                }
                Step::Char(set, to) if class.is_some_and(|class| classes.holds(set, class)) => {
                    machine.slots.copy_from_slice(slots);
                    if step == program.search + 1 {
                        machine.slots[0] = end;
                    }
                    machine.add(&mut next, to, end, kinds);
                }
                _ => {}
            }
        }
        at = end;
        std::mem::swap(&mut now, &mut next);
    }
    charge(work);
    (found, at)
}
