use crate::regex::pike::{NOWHERE, Todo};
use crate::regex::program::{Classes, Program, Step, holds};
use crate::value::charge;

struct Ahead<'a> {
    steps: &'a [Step],
    classes: &'a Classes,
    text: &'a str,
    leads: Vec<Vec<u32>>,
    todo: Vec<u32>,
}

type Reach = Vec<bool>;
type See<'a> = dyn FnMut(Vec<usize>) -> Result<(), String> + 'a;

impl Ahead<'_> {
    fn reach(&mut self, at: usize, next: Option<&Reach>) -> Reach {
        let class = self.text[at..]
            .chars()
            .next()
            .map(|c| self.classes.class(c));
        let kinds = (
            self.classes.before(self.text, at),
            self.classes.after(self.text, at),
        );
        let mut reach = vec![false; self.steps.len()];
        for (step, kind) in self.steps.iter().enumerate() {
            let found = match (kind, class, next) {
                (Step::Match, ..) => true,
                (Step::Char(set, to), Some(class), Some(next)) => {
                    next[*to as usize] && self.classes.holds(*set, class)
                }
                _ => false,
            };
            if found {
                self.todo.push(step as u32);
            }
        }
        while let Some(step) = self.todo.pop() {
            if std::mem::replace(&mut reach[step as usize], true) {
                continue;
            }
            for &lead in &self.leads[step as usize] {
                let open = match self.steps[lead as usize] {
                    Step::Look(look) => holds(look, kinds.0, kinds.1),
                    _ => true,
                };
                if open {
                    self.todo.push(lead);
                }
            }
        }
        reach
    }
}

fn leads(steps: &[Step]) -> Vec<Vec<u32>> {
    let mut leads = vec![Vec::new(); steps.len()];
    for (step, kind) in (0..).zip(steps) {
        match *kind {
            Step::Jump(to) => leads[to as usize].push(step),
            Step::Split(first, second) => {
                leads[first as usize].push(step);
                leads[second as usize].push(step);
            }
            Step::Save(_) | Step::Look(_) => leads[step as usize + 1].push(step),
            Step::Char(..) | Step::Match => {}
        }
    }
    leads
}

fn follow(steps: &[Step], from: u32, at: usize, reach: &Reach, slots: &mut [usize]) -> u32 {
    let mut seen = vec![false; steps.len()];
    let mut todo = vec![Todo::Step(from)];
    while let Some(next) = todo.pop() {
        let mut step = match next {
            Todo::Step(step) => step,
            Todo::Restore(slot, old) => {
                slots[slot] = old;
                continue;
            }
        };
        while reach[step as usize] && !std::mem::replace(&mut seen[step as usize], true) {
            match steps[step as usize] {
                Step::Jump(to) => step = to,
                Step::Split(first, second) => {
                    todo.push(Todo::Step(second));
                    step = first;
                }
                Step::Save(slot) => {
                    let slot = slot as usize;
                    todo.push(Todo::Restore(slot, slots[slot]));
                    slots[slot] = at;
                    step += 1;
                }
                Step::Look(_) => step += 1,
                Step::Char(..) | Step::Match => return step,
            }
        }
    }
    unreachable!("a step that reaches the end has a way to it")
}

struct Walk<'a> {
    steps: &'a [Step],
    slots: usize,
    next: usize,
    open: Option<(u32, Vec<usize>)>,
}

impl Walk<'_> {
    fn pass(&mut self, at: usize, reach: &Reach, see: &mut See) -> Result<(), String> {
        loop {
            let (step, mut slots) = match self.open.take() {
                Some(open) => open,
                None if at >= self.next && reach[0] => {
                    let mut slots = vec![NOWHERE; self.slots];
                    slots[0] = at;
                    (0, slots)
                }
                None => return Ok(()),
            };
            let step = follow(self.steps, step, at, reach, &mut slots);
            if let Step::Char(_, to) = self.steps[step as usize] {
                self.open = Some((to, slots));
                return Ok(());
            }
            slots[1] = at;
            if slots[0] == at {
                self.next = at + 1;
            }
            see(slots)?;
        }
    }
}

pub fn each(
    program: &Program,
    classes: &Classes,
    text: &str,
    from: usize,
    see: &mut See,
) -> Result<(), String> {
    let steps = &program.steps[..program.search as usize];
    charge(
        steps
            .len()
            .saturating_mul(text.len() - from)
            .saturating_mul(3),
    );
    let mut ahead = Ahead {
        steps,
        classes,
        text,
        leads: leads(steps),
        todo: Vec::new(),
    };
    let stride = (text.len() - from).isqrt().max(64);
    let last = ahead.reach(text.len(), None);
    let mut marks = vec![(text.len(), last.clone())];
    let mut reach = last.clone();
    for (count, (at, _)) in (1..).zip(text[from..].char_indices().rev()) {
        reach = ahead.reach(from + at, Some(&reach));
        if count % stride == 0 {
            marks.push((from + at, reach.clone()));
        }
    }
    let mut walk = Walk {
        steps,
        slots: program.slots,
        next: from,
        open: None,
    };
    let mut done = from;
    while let Some((mark, mut reach)) = marks.pop() {
        let mut block = Vec::new();
        for (at, _) in text[done..mark].char_indices().rev() {
            reach = ahead.reach(done + at, Some(&reach));
            block.push((done + at, reach.clone()));
        }
        for (at, reach) in block.iter().rev() {
            walk.pass(*at, reach, see)?;
        }
        done = mark;
    }
    walk.pass(text.len(), &last, see)
}
