use std::collections::{HashMap, HashSet};

use super::{Checker, declared};
use crate::compiler::{walk_block, walk_expr};
use crate::error::Error;
use crate::parser::{ArmBody, Block, Expr, Op, Stmt, Type};
use crate::property::{Node, bind, visit_block, visit_expr};

pub(super) type Known = HashSet<(usize, String)>;

#[derive(Default)]
struct Frame {
    base: usize,
    assigned: HashSet<String>,
    shared: HashSet<String>,
}

#[derive(Default)]
struct Loop {
    again: Option<Known>,
    out: Option<Known>,
}

pub(super) struct Turn {
    pub start: Known,
    pub out: Option<Known>,
}

pub(super) struct Flow {
    pub known: Known,
    frames: Vec<Frame>,
    loops: Vec<Loop>,
    lost: HashMap<*const Block, Known>,
    bound: HashSet<String>,
    globals: HashSet<String>,
}

impl Default for Flow {
    fn default() -> Self {
        Flow {
            known: Known::new(),
            frames: vec![Frame::default()],
            loops: Vec::new(),
            lost: HashMap::new(),
            bound: HashSet::new(),
            globals: HashSet::new(),
        }
    }
}

impl Frame {
    fn of(body: &Block, base: usize) -> Self {
        let mut shared = HashSet::new();
        visit_block(body, &mut |node| {
            let mut free = HashSet::new();
            let inner: &Block = match node {
                Node::Expr(function @ Expr::Function { body, .. }) => {
                    walk_expr(function, false, &mut free);
                    body
                }
                Node::Stmt(Stmt::Test(_, _, body)) => {
                    walk_block(body, true, &mut free);
                    body
                }
                _ => return true,
            };
            visit_block(inner, &mut |node| {
                if let Node::Stmt(Stmt::Assign(name, _)) = node
                    && free.contains(name)
                {
                    shared.insert(name.clone());
                }
                true
            });
            false
        });
        let mut assigned = assigned(body);
        assigned.extend(shared.iter().cloned());
        Frame {
            base,
            assigned,
            shared,
        }
    }
}

impl Flow {
    pub fn begin(&mut self, program: &Block) {
        let found = Frame::of(program, 0);
        let root = &mut self.frames[0];
        root.assigned.extend(found.assigned);
        root.shared.extend(found.shared);
        let mut bound = HashSet::new();
        visit_block(program, &mut |node| {
            bind(node, &mut bound);
            true
        });
        self.bound.extend(bound.into_iter().map(str::to_string));
        for name in program.iter().flat_map(|(_, stmt)| declared(stmt)) {
            self.bound.insert(name.to_string());
            if !self.globals.insert(name.to_string()) {
                root.assigned.insert(name.to_string());
            }
        }
    }

    pub fn end(&mut self) {
        self.known.clear();
        self.frames.truncate(1);
        self.loops.clear();
        self.lost.clear();
    }

    pub fn enter(&mut self, base: usize, body: &Block) -> Known {
        self.frames.push(Frame::of(body, base));
        let outside = self.known.clone();
        let mut known = std::mem::take(&mut self.known);
        known.retain(|(at, name)| self.holds(*at, name));
        self.known = known;
        outside
    }

    pub fn leave(&mut self, outside: Known) {
        self.frames.pop();
        self.known = outside;
    }

    fn holds(&self, at: usize, name: &str) -> bool {
        let owner = self.frames.iter().rposition(|frame| frame.base <= at);
        owner.is_some_and(|owner| {
            let frame = &self.frames[owner];
            if owner + 1 == self.frames.len() {
                !frame.shared.contains(name)
            } else {
                !frame.assigned.contains(name)
            }
        })
    }

    pub fn jump(&mut self, stmt: &Stmt) {
        if let Some(turn) = self.loops.last_mut() {
            let end = match stmt {
                Stmt::Continue => &mut turn.again,
                _ => &mut turn.out,
            };
            match end {
                Some(end) => end.retain(|place| self.known.contains(place)),
                None => *end = Some(self.known.clone()),
            }
        }
    }

    pub fn meet(&mut self, other: &Known) {
        self.known.retain(|place| other.contains(place));
    }
}

fn note_assigned(node: Node, names: &mut HashSet<String>) -> bool {
    if let Node::Stmt(Stmt::Assign(name, _)) = node {
        names.insert(name.clone());
    }
    !matches!(
        node,
        Node::Expr(Expr::Function { .. }) | Node::Stmt(Stmt::Test(..))
    )
}

fn assigned(block: &Block) -> HashSet<String> {
    let mut names = HashSet::new();
    visit_block(block, &mut |node| note_assigned(node, &mut names));
    names
}

fn assigned_in(expr: &Expr) -> HashSet<String> {
    let mut names = HashSet::new();
    visit_expr(expr, &mut |node| note_assigned(node, &mut names));
    names
}

fn breaks_out(block: &Block) -> bool {
    fn see(node: Node, found: &mut bool) -> bool {
        match node {
            Node::Stmt(Stmt::Break) => *found = true,
            Node::Stmt(Stmt::While(head, _) | Stmt::For(_, head, _)) => {
                visit_expr(head, &mut |node| see(node, found));
                return false;
            }
            Node::Expr(Expr::Function { .. }) => return false,
            _ => {}
        }
        true
    }
    let mut found = false;
    visit_block(block, &mut |node| see(node, &mut found));
    found
}

pub(super) fn bare(expr: &Expr) -> &Expr {
    match expr {
        Expr::Line(_, inner) => bare(inner),
        other => other,
    }
}

fn not_none(condition: &Expr, holds: bool) -> HashSet<&str> {
    match condition {
        Expr::Line(_, inner) => not_none(inner, holds),
        Expr::Not(inner) => not_none(inner, !holds),
        Expr::Binary(left, op @ (Op::And | Op::Or), right) => {
            let mut left = not_none(left, holds);
            let right = not_none(right, holds);
            if matches!(op, Op::And) == holds {
                left.extend(right);
            } else {
                left.retain(|name| right.contains(name));
            }
            left
        }
        Expr::Binary(left, op @ (Op::Equal | Op::NotEqual), right)
            if matches!(op, Op::NotEqual) == holds =>
        {
            match (bare(left), bare(right)) {
                (Expr::Variable(name), Expr::None) | (Expr::None, Expr::Variable(name)) => {
                    HashSet::from([name.as_str()])
                }
                _ => HashSet::new(),
            }
        }
        _ => HashSet::new(),
    }
}

impl Checker {
    fn place_of(&self, name: &str) -> Option<usize> {
        let local = (1..self.scopes.len())
            .rev()
            .find(|&at| self.scopes[at].contains_key(name));
        let global = || self.scopes[0].contains_key(name) && !self.later.contains_key(name);
        local.or_else(|| global().then_some(0))
    }

    pub(super) fn is_known(&self, name: &str) -> bool {
        !self.flow.known.is_empty()
            && self
                .place_of(name)
                .is_some_and(|at| self.flow.known.contains(&(at, name.to_string())))
    }

    pub(super) fn know(&mut self, name: &str) {
        if let Some(at) = self.place_of(name)
            && matches!(
                self.scopes[at].get(name).map(Type::plain),
                Some(Type::Optional(_))
            )
            && self.flow.holds(at, name)
        {
            self.flow.known.insert((at, name.to_string()));
        }
    }

    pub(super) fn changed(&mut self, name: &str, value: &Type) {
        if let Some(at) = self.place_of(name) {
            self.flow.known.remove(&(at, name.to_string()));
        }
        if !matches!(value, Type::Any | Type::None | Type::Optional(_)) {
            self.know(name);
        }
    }

    pub(super) fn suppose(&mut self, condition: &Expr, holds: bool) {
        let names = not_none(condition, holds);
        if names.is_empty() {
            return;
        }
        let changed = assigned_in(condition);
        for name in names {
            if !changed.contains(name) {
                self.know(name);
            }
        }
    }

    pub(super) fn turns(
        &mut self,
        body: &Block,
        mut turn: impl FnMut(&mut Self) -> Result<(), Error>,
    ) -> Result<Turn, Error> {
        let mut start = std::mem::take(&mut self.flow.known);
        loop {
            if let Some(lost) = self.flow.lost.get(&std::ptr::from_ref(body)) {
                start.retain(|place| !lost.contains(place));
            }
            let seen = self.seen();
            self.flow.known.clone_from(&start);
            self.flow.loops.push(Loop::default());
            let result = turn(self);
            let ends = self.flow.loops.pop().unwrap_or_default();
            result?;
            let mut lost = start.clone();
            lost.retain(|place| {
                let at_the_end = self.leaves(body) || self.flow.known.contains(place);
                let again = ends.again.as_ref();
                !at_the_end || again.is_some_and(|known| !known.contains(place))
            });
            if lost.is_empty() {
                return Ok(Turn {
                    start,
                    out: ends.out,
                });
            }
            self.flow.lost.entry(body).or_default().extend(lost);
            self.unsee(&seen);
        }
    }

    fn seen(&self) -> [usize; 6] {
        let function = self.functions.last();
        [
            self.names.len(),
            self.more.len(),
            self.holes.len(),
            self.missing.len(),
            function.map_or(0, |function| function.returned.len()),
            function.map_or(0, |function| function.used.len()),
        ]
    }

    fn unsee(&mut self, seen: &[usize; 6]) {
        let [names, more, holes, missing, returned, used] = *seen;
        self.names.truncate(names);
        self.more.truncate(more);
        self.holes.truncate(holes);
        self.missing.truncate(missing);
        if let Some(function) = self.functions.last_mut() {
            function.returned.truncate(returned);
            function.used.truncate(used);
        }
    }

    fn is_built_in(&self, name: &str) -> bool {
        !self.flow.bound.contains(name)
    }

    pub(super) fn suppose_asserted(&mut self, expr: &Expr) {
        if let Expr::Call(callee, args) = bare(expr)
            && let (Expr::Variable(name), Some(condition)) = (bare(callee), args.first())
            && name == "assert"
            && self.is_built_in(name)
        {
            self.suppose(condition, true);
        }
    }

    pub(super) fn leaves(&self, block: &Block) -> bool {
        block.iter().any(|(_, stmt)| match stmt {
            Stmt::Return(_) | Stmt::Break | Stmt::Continue => true,
            Stmt::If(Expr::Bool(true), then, None) => self.leaves(then),
            Stmt::If(_, then, Some(otherwise)) => self.leaves(then) && self.leaves(otherwise),
            Stmt::While(Expr::Bool(true), body) => !breaks_out(body),
            Stmt::Expr(expr) => self.ends(expr),
            _ => false,
        })
    }

    pub(super) fn arm_leaves(&self, body: &ArmBody) -> bool {
        match body {
            ArmBody::Block(block) => self.leaves(block),
            ArmBody::Expr(expr) => self.ends(expr),
        }
    }

    fn ends(&self, expr: &Expr) -> bool {
        match bare(expr) {
            Expr::Hole(..) => true,
            Expr::Match(_, arms) => {
                !arms.is_empty() && arms.iter().all(|arm| self.arm_leaves(&arm.body))
            }
            Expr::Call(callee, _) => match bare(callee) {
                Expr::Variable(name) => name == "contract#",
                Expr::Field(owner, method, _) => {
                    method == "exit"
                        && matches!(bare(owner), Expr::Variable(name) if name == "Process" && self.is_built_in(name))
                }
                _ => false,
            },
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
