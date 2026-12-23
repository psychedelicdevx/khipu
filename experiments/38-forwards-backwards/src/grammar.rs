use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use khipu::parser::{Arm, ArmBody, Block, Expr, Op, Pattern, Stmt, Type};

use crate::term::{Id, Node, Terms, number, quoted, sign};

pub type Text = Vec<Piece>;
type Env = HashMap<String, Val>;

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Lit(String),
    Show(Id),
    Str(Id),
    Entry(Vec<String>, Id),
    Alt(Vec<Branch>),
    Rep(Box<Rep>),
    Call(String, Id),
    Before(Option<bool>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub tests: Vec<Test>,
    pub text: Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rep {
    pub source: Id,
    pub vars: Vec<Id>,
    pub index: Id,
    pub between: String,
    pub item: Text,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Holds(Id, bool),
    Is(Id, String, String, Vec<Id>),
    Left(Id, Vec<Id>),
}

#[derive(Clone, Default)]
struct Facts {
    tests: Vec<Test>,
    pins: Vec<(Id, f64)>,
}

struct Function {
    params: Vec<String>,
    body: Arc<Block>,
    env: Env,
}

#[derive(Clone)]
enum Val {
    Term(Id),
    Text(Text),
    List(Vec<Val>),
    Mapped(Box<Rep>),
    Func(Rc<Function>),
}

impl PartialEq for Val {
    fn eq(&self, other: &Val) -> bool {
        match (self, other) {
            (Val::Term(a), Val::Term(b)) => a == b,
            (Val::Text(a), Val::Text(b)) => a == b,
            (Val::List(a), Val::List(b)) => a == b,
            (Val::Mapped(a), Val::Mapped(b)) => a == b,
            (Val::Func(a), Val::Func(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

enum Exit {
    Fell(Env),
    Returned(Val),
}

pub struct Rule {
    pub param: Id,
    pub text: Text,
}

pub struct Grammar {
    pub terms: Terms,
    pub rules: BTreeMap<String, Rule>,
    pub used: BTreeSet<&'static str>,
    waiting: Vec<String>,
    long: Id,
}

type Made<T> = Result<T, String>;

fn returns(block: &Block) -> bool {
    block.iter().any(|(_, stmt)| match stmt {
        Stmt::Return(_) => true,
        Stmt::If(_, a, b) => returns(a) || b.as_ref().is_some_and(returns),
        Stmt::While(_, a) | Stmt::For(_, _, a) => returns(a),
        Stmt::Expr(Expr::Match(_, arms)) => arms
            .iter()
            .any(|arm| matches!(&arm.body, ArmBody::Block(body) if returns(body))),
        _ => false,
    })
}

fn assigned(block: &Block, found: &mut Vec<String>) {
    for (_, stmt) in block {
        match stmt {
            Stmt::Assign(name, _) => found.push(name.clone()),
            Stmt::If(_, a, b) => {
                assigned(a, found);
                if let Some(b) = b {
                    assigned(b, found);
                }
            }
            Stmt::While(_, a) | Stmt::For(_, _, a) => assigned(a, found),
            _ => {}
        }
    }
}

fn plain(e: &Expr) -> &Expr {
    match e {
        Expr::Line(_, inner) => plain(inner),
        e => e,
    }
}

fn step_of(body: &Block, name: &str) -> Option<usize> {
    body.iter().find_map(|(_, stmt)| match stmt {
        Stmt::Assign(target, value) if target == name => match plain(value) {
            Expr::Binary(a, Op::Add, b) => match (plain(a), plain(b)) {
                (Expr::Variable(from), Expr::Number(n)) if from == name && *n >= 1.0 => {
                    Some(*n as usize)
                }
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

fn is_contract(otherwise: Option<&Block>) -> bool {
    otherwise.is_some_and(|block| {
        matches!(block.as_slice(), [(_, Stmt::Expr(fail))]
            if khipu::parser::contract_text(fail).is_some())
    })
}

fn only_text(text: &[Piece]) -> Option<String> {
    text.iter()
        .map(|piece| match piece {
            Piece::Lit(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn filled(text: &[Piece]) -> Option<bool> {
    let each: Vec<Option<bool>> = text
        .iter()
        .map(|piece| match piece {
            Piece::Lit(text) => Some(!text.is_empty()),
            Piece::Show(_) => Some(true),
            Piece::Entry(options, _) => options.iter().all(|o| !o.is_empty()).then_some(true),
            Piece::Before(known) => *known,
            Piece::Alt(branches) => branches
                .iter()
                .all(|branch| filled(&branch.text) == Some(true))
                .then_some(true),
            Piece::Str(_) | Piece::Rep(_) | Piece::Call(..) => None,
        })
        .collect();
    if each.contains(&Some(true)) {
        Some(true)
    } else if each.iter().all(|known| *known == Some(false)) {
        Some(false)
    } else {
        None
    }
}

impl Grammar {
    pub fn of(terms: Terms, writer: &str) -> Made<Grammar> {
        let mut grammar = Grammar {
            terms,
            rules: BTreeMap::new(),
            used: BTreeSet::new(),
            waiting: vec![writer.to_string()],
            long: 0,
        };
        grammar.long = grammar.terms.var("long#", Type::Number);
        while let Some(name) = grammar.waiting.pop() {
            if grammar.rules.contains_key(&name) {
                continue;
            }
            let Some(Expr::Function {
                params,
                param_types,
                body,
                ..
            }) = grammar.terms.functions.get(&name).cloned()
            else {
                return Err(format!("{name} is not a function"));
            };
            let ([param], [Some(ty)]) = (params.as_slice(), param_types.as_slice()) else {
                return Err(format!("{name} does not have one parameter with a type"));
            };
            let input = grammar.terms.var(&format!("{param}#{name}"), ty.clone());
            let env = Env::from([(param.clone(), Val::Term(input))]);
            let facts = Facts::default();
            let text = match grammar.run(&body, env, &facts)? {
                Exit::Returned(value) => grammar.text(&value, &facts)?,
                Exit::Fell(_) => return Err(format!("{name} can end without a text")),
            };
            grammar.rules.insert(name, Rule { param: input, text });
        }
        Ok(grammar)
    }

    fn method(&mut self, target: Id, name: &str) -> Id {
        self.terms
            .make(Node::Method(target, name.to_string(), Vec::new()))
    }

    fn is_none(&mut self, id: Id) -> Id {
        let none = self
            .terms
            .constant(&khipu::interpreter::Value::None)
            .unwrap();
        self.terms.make(Node::Bin(id, "==", none))
    }

    fn decide(&mut self, condition: Id, facts: &Facts) -> Option<bool> {
        if let Node::Bool(known) = self.terms.node(condition) {
            return Some(*known);
        }
        for test in &facts.tests {
            if let Test::Holds(id, known) = test
                && *id == condition
            {
                return Some(*known);
            }
        }
        match self.terms.node(condition).clone() {
            Node::Not(inner) => return self.decide(inner, facts).map(|known| !known),
            Node::Bin(a, "!=", b) => {
                let same = self.terms.make(Node::Bin(a, "==", b));
                return self.decide(same, facts).map(|known| !known);
            }
            Node::Bin(a, "&&", b) => {
                return match (self.decide(a, facts), self.decide(b, facts)) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                };
            }
            Node::Bin(a, "||", b) => {
                return match (self.decide(a, facts), self.decide(b, facts)) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                };
            }
            _ => {}
        }
        let mut pins = facts.pins.clone();
        pins.push((self.long, 5.0));
        let pinned = self.terms.with(condition, &pins);
        match self.terms.node(pinned) {
            Node::Bool(known) => Some(*known),
            _ => None,
        }
    }

    fn split(&mut self, condition: Id, holds: bool) -> Vec<Test> {
        match (self.terms.node(condition).clone(), holds) {
            (Node::Not(inner), _) => self.split(inner, !holds),
            (Node::Bin(a, "!=", b), _) => {
                let same = self.terms.make(Node::Bin(a, "==", b));
                self.split(same, !holds)
            }
            (Node::Bin(a, "&&", b), true) | (Node::Bin(a, "||", b), false) => {
                let mut tests = self.split(a, holds);
                tests.extend(self.split(b, holds));
                tests
            }
            _ => vec![Test::Holds(condition, holds)],
        }
    }

    fn knowing(facts: &Facts, tests: &[Test]) -> Facts {
        let mut facts = facts.clone();
        facts.tests.extend(tests.iter().cloned());
        facts
    }

    fn is_text(&self, value: &Val) -> bool {
        match value {
            Val::Text(_) => true,
            Val::Term(id) => *self.terms.kind(*id) == Type::Str,
            _ => false,
        }
    }

    fn text(&mut self, value: &Val, facts: &Facts) -> Made<Text> {
        let id = match value {
            Val::Text(text) => return Ok(text.clone()),
            Val::Term(id) => *id,
            _ => return Err("a list or a function is put into the text".to_string()),
        };
        match self.terms.node(id).clone() {
            Node::Num(bits) => return Ok(vec![Piece::Lit(number(f64::from_bits(bits)))]),
            Node::Str(text) if text.is_empty() => return Ok(Vec::new()),
            Node::Str(text) => return Ok(vec![Piece::Lit(text)]),
            Node::Bool(b) => return Ok(vec![Piece::Lit(b.to_string())]),
            Node::None => return Ok(vec![Piece::Lit("none".to_string())]),
            Node::Index(table, at) if self.terms.is_const(table) => {
                let options = match self.terms.node(table).clone() {
                    Node::Str(text) => Some(text.chars().map(String::from).collect()),
                    Node::List(items) => items
                        .iter()
                        .map(|&item| match self.terms.node(item) {
                            Node::Str(text) => Some(text.clone()),
                            _ => None,
                        })
                        .collect(),
                    _ => None,
                };
                if let Some(options) = options {
                    self.used.insert("table");
                    return Ok(vec![Piece::Entry(options, at)]);
                }
            }
            _ => {}
        }
        match self.terms.ty(id).clone() {
            Type::Str => Ok(vec![Piece::Str(id)]),
            Type::Number => Ok(vec![Piece::Show(id)]),
            Type::Bool => {
                let one = |text: &str, holds| Branch {
                    tests: vec![Test::Holds(id, holds)],
                    text: vec![Piece::Lit(text.to_string())],
                };
                Ok(vec![Piece::Alt(vec![
                    one("true", true),
                    one("false", false),
                ])])
            }
            Type::Optional(inner) => {
                let missing = self.is_none(id);
                let present = match *inner {
                    Type::Str => vec![Piece::Str(id)],
                    Type::Number => vec![Piece::Show(id)],
                    _ => return Err(format!("the text of {} is not known", self.terms.named(id))),
                };
                match self.decide(missing, facts) {
                    Some(true) => Ok(vec![Piece::Lit("none".to_string())]),
                    Some(false) => Ok(present),
                    None => Ok(vec![Piece::Alt(vec![
                        Branch {
                            tests: vec![Test::Holds(missing, true)],
                            text: vec![Piece::Lit("none".to_string())],
                        },
                        Branch {
                            tests: vec![Test::Holds(missing, false)],
                            text: present,
                        },
                    ])]),
                }
            }
            ty => Err(format!(
                "{} has the type {ty}, and how that prints is not known",
                self.terms.named(id)
            )),
        }
    }

    fn join(&mut self, branches: Vec<(Vec<Test>, Val)>, facts: &Facts) -> Made<Val> {
        if branches.iter().all(|(_, value)| *value == branches[0].1) {
            return Ok(branches[0].1.clone());
        }
        if branches.iter().any(|(_, value)| self.is_text(value)) {
            let mut texts = Vec::new();
            for (tests, value) in branches {
                let known = Self::knowing(facts, &tests);
                texts.push((tests, self.text(&value, &known)?));
            }
            let mut same = 0;
            while texts
                .iter()
                .all(|(_, text)| text.get(same).is_some() && text.get(same) == texts[0].1.get(same))
            {
                same += 1;
            }
            let mut out = texts[0].1[..same].to_vec();
            let mut found = Vec::new();
            for (tests, mut text) in texts {
                text.drain(..same);
                if let [Piece::Alt(inner)] = text.as_slice() {
                    for branch in inner {
                        let mut all = tests.clone();
                        all.extend(branch.tests.iter().cloned());
                        found.push(Branch {
                            tests: all,
                            text: branch.text.clone(),
                        });
                    }
                } else {
                    found.push(Branch { tests, text });
                }
            }
            self.used.insert("branch");
            out.push(Piece::Alt(found));
            return Ok(Val::Text(out));
        }
        if let [(tests, Val::Term(a)), (_, Val::Term(b))] = branches.as_slice()
            && let [Test::Holds(condition, holds)] = tests.as_slice()
        {
            let (a, b) = if *holds { (*a, *b) } else { (*b, *a) };
            return Ok(Val::Term(self.terms.make(Node::Cond(*condition, a, b))));
        }
        Err("a branch chooses between values that are not texts".to_string())
    }

    fn run(&mut self, stmts: &[(usize, Stmt)], mut env: Env, facts: &Facts) -> Made<Exit> {
        for (at, (line, stmt)) in stmts.iter().enumerate() {
            let rest = &stmts[at + 1..];
            let place = |error: String| {
                if error.starts_with("line ") {
                    error
                } else {
                    format!("line {line}: {error}")
                }
            };
            match stmt {
                Stmt::Let(name, _, value) | Stmt::Assign(name, value) => {
                    let value = self.eval(value, &env, facts).map_err(place)?;
                    env.insert(name.clone(), value);
                }
                Stmt::Return(Some(value)) => {
                    return Ok(Exit::Returned(
                        self.eval(value, &env, facts).map_err(place)?,
                    ));
                }
                Stmt::If(_, then, otherwise)
                    if then.is_empty() && is_contract(otherwise.as_ref()) => {}
                Stmt::If(condition, then, otherwise) => {
                    let condition = self.term(condition, &env, facts).map_err(place)?;
                    let empty = Vec::new();
                    let otherwise = otherwise.as_ref().unwrap_or(&empty);
                    if let Some(known) = self.decide(condition, facts) {
                        let chosen = if known { then } else { otherwise };
                        match self.run(chosen, env.clone(), facts)? {
                            Exit::Fell(after) => env = kept(&env, after, chosen),
                            returned => return Ok(returned),
                        }
                        continue;
                    }
                    let choices = [
                        (self.split(condition, true), then.clone()),
                        (self.split(condition, false), otherwise.clone()),
                    ];
                    if let Some(exit) = self.choose(&choices, rest, &mut env, facts)? {
                        return Ok(exit);
                    }
                }
                Stmt::Expr(value) if matches!(plain(value), Expr::Match(..)) => {
                    let Expr::Match(subject, arms) = plain(value) else {
                        unreachable!()
                    };
                    let subject = self.term(subject, &env, facts).map_err(place)?;
                    let mut choices = Vec::new();
                    for (tests, bound, body) in self.arms(subject, arms)? {
                        let ArmBody::Block(body) = body else {
                            return Err(place("this match does nothing".to_string()));
                        };
                        env.extend(bound);
                        choices.push((tests, body));
                    }
                    if let Some(exit) = self.choose(&choices, rest, &mut env, facts)? {
                        return Ok(exit);
                    }
                }
                Stmt::For(name, items, body) => {
                    env = self
                        .each(name, items, body, env, facts, *line)
                        .map_err(place)?;
                }
                Stmt::While(condition, body) => {
                    return self
                        .steps(condition, body, rest, env, facts, *line)
                        .map_err(place);
                }
                _ => {
                    return Err(place(
                        "this statement is not one the method reads".to_string(),
                    ));
                }
            }
        }
        Ok(Exit::Fell(env))
    }

    fn choose(
        &mut self,
        choices: &[(Vec<Test>, Block)],
        rest: &[(usize, Stmt)],
        env: &mut Env,
        facts: &Facts,
    ) -> Made<Option<Exit>> {
        if choices.iter().any(|(_, body)| returns(body)) {
            let mut branches = Vec::new();
            for (tests, body) in choices {
                let mut whole = body.clone();
                whole.extend(rest.iter().cloned());
                match self.run(&whole, env.clone(), &Self::knowing(facts, tests))? {
                    Exit::Returned(value) => branches.push((tests.clone(), value)),
                    Exit::Fell(_) => return Err("a branch ends without a text".to_string()),
                }
            }
            return Ok(Some(Exit::Returned(self.join(branches, facts)?)));
        }
        let mut after = Vec::new();
        for (tests, body) in choices {
            match self.run(body, env.clone(), &Self::knowing(facts, tests))? {
                Exit::Fell(changed) => after.push((tests.clone(), kept(env, changed, body))),
                Exit::Returned(_) => unreachable!(),
            }
        }
        let names: Vec<String> = env.keys().cloned().collect();
        for name in names {
            let branches: Vec<(Vec<Test>, Val)> = after
                .iter()
                .map(|(tests, env)| (tests.clone(), env[&name].clone()))
                .collect();
            let joined = self.join(branches, facts)?;
            env.insert(name, joined);
        }
        Ok(None)
    }

    fn arms(
        &mut self,
        subject: Id,
        arms: &[Arm],
    ) -> Made<Vec<(Vec<Test>, Vec<(String, Val)>, ArmBody)>> {
        let mut found = Vec::new();
        let mut earlier: Vec<Test> = Vec::new();
        for arm in arms {
            let mut bound = Vec::new();
            let tests = match &arm.pattern {
                Pattern::Wildcard => earlier.clone(),
                Pattern::Bind(name) => {
                    bound.push((name.clone(), Val::Term(subject)));
                    earlier.clone()
                }
                Pattern::Literal(value) => {
                    let value = self.term(value, &Env::new(), &Facts::default())?;
                    let same = self.terms.make(Node::Bin(subject, "==", value));
                    earlier.push(Test::Holds(same, false));
                    vec![Test::Holds(same, true)]
                }
                Pattern::Variant {
                    variant, bindings, ..
                } => {
                    let Type::Named(owner) = self.terms.ty(subject).clone() else {
                        return Err("a match on a value of unknown type".to_string());
                    };
                    let types = self.terms.enums[&owner]
                        .variants
                        .iter()
                        .find(|(name, _)| name == variant)
                        .map(|(_, types)| types.clone())
                        .unwrap_or_default();
                    let mut vars = Vec::new();
                    for (at, (name, ty)) in bindings.iter().zip(types).enumerate() {
                        let var = format!("{name}#{subject}#{variant}#{at}");
                        let var = self.terms.var(&var, ty);
                        vars.push(var);
                        bound.push((name.clone(), Val::Term(var)));
                    }
                    self.used.insert("variant");
                    vec![Test::Is(subject, owner, variant.clone(), vars)]
                }
            };
            found.push((tests, bound, arm.body.clone()));
        }
        Ok(found)
    }

    fn each(
        &mut self,
        name: &str,
        items: &Expr,
        body: &Block,
        mut env: Env,
        facts: &Facts,
        line: usize,
    ) -> Made<Env> {
        let items = self.eval(items, &env, facts)?;
        let known = match &items {
            Val::List(items) => Some(items.clone()),
            Val::Term(id) => match self.terms.node(*id).clone() {
                Node::List(items) => Some(items.into_iter().map(Val::Term).collect()),
                Node::Str(text) => {
                    let letters: Vec<String> = text.chars().map(String::from).collect();
                    Some(
                        letters
                            .iter()
                            .map(|c| Val::Term(self.terms.text(c)))
                            .collect(),
                    )
                }
                _ => None,
            },
            _ => return Err("a loop over something that is not a list".to_string()),
        };
        if let Some(known) = known {
            for item in known {
                let mut inside = env.clone();
                inside.insert(name.to_string(), item);
                match self.run(body, inside, facts)? {
                    Exit::Fell(after) => env = kept(&env, after, body),
                    Exit::Returned(_) => return Err("a loop that returns".to_string()),
                }
            }
            return Ok(env);
        }
        let Val::Term(items) = items else {
            unreachable!()
        };
        let mut source = items;
        let mut counted = false;
        if let Node::Fn(called, args) = self.terms.node(items).clone()
            && called == "range"
        {
            let Some(&[end]) = args.first_chunk::<1>().filter(|_| args.len() == 1) else {
                return Err("a range that does not start at 0".to_string());
            };
            let Node::Method(target, called, _) = self.terms.node(end).clone() else {
                return Err("a range that does not end at a length".to_string());
            };
            if called != "len" {
                return Err("a range that does not end at a length".to_string());
            }
            source = target;
            counted = true;
        }
        let (index, vars) = self.places(source, 1, line);
        env.insert(
            name.to_string(),
            Val::Term(if counted { index } else { vars[0] }),
        );
        self.used.insert("loop");
        self.repeat(source, source, index, vars, None, body, env, facts)
    }

    fn places(&mut self, source: Id, step: usize, line: usize) -> (Id, Vec<Id>) {
        let index = self.terms.var(&format!("i#{source}#{line}"), Type::Number);
        let vars = self.items_at(source, index, step, &format!("item#{source}#{line}"));
        (index, vars)
    }

    fn items_at(&mut self, source: Id, index: Id, count: usize, name: &str) -> Vec<Id> {
        let ty = match self.terms.kind(source) {
            Type::List(inner) => (**inner).clone(),
            Type::Bytes => Type::Number,
            _ => Type::Str,
        };
        let letters = *self.terms.kind(source) == Type::Str
            || matches!(self.terms.node(source), Node::Method(_, name, _) if name == "chars");
        let octets = *self.terms.kind(source) == Type::Bytes;
        (0..count)
            .map(|at| {
                let var = self.terms.var(&format!("{name}#{at}"), ty.clone());
                if octets {
                    self.terms.octets.insert(var);
                }
                if letters {
                    self.terms.letters.insert(var);
                }
                let mut place = index;
                if at > 0 {
                    let more = self.terms.num(at as f64);
                    place = self.terms.make(Node::Bin(index, "+", more));
                }
                let item = self.terms.make(Node::Index(source, place));
                if item != var {
                    self.terms.items.insert(item, var);
                }
                var
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn repeat(
        &mut self,
        source: Id,
        key: Id,
        index: Id,
        vars: Vec<Id>,
        cursor: Option<&str>,
        body: &Block,
        env: Env,
        facts: &Facts,
    ) -> Made<Env> {
        let mut names = Vec::new();
        assigned(body, &mut names);
        names.sort();
        names.dedup();
        names.retain(|name| env.contains_key(name) && Some(name.as_str()) != cursor);
        let (texts, others): (Vec<String>, Vec<String>) =
            names.into_iter().partition(|name| self.is_text(&env[name]));
        let [out] = texts.as_slice() else {
            return Err(format!("a loop that adds to {} texts", texts.len()));
        };
        let before = self.text(&env[out], facts)?;
        let started = filled(&before);
        let len = self.method(source, "len");
        let step = vars.len() as f64;
        let mut pass = |place: f64, count: f64, start: &Env| -> Made<(Text, Env)> {
            let mut inside = start.clone();
            let before = if place == 0.0 { started } else { Some(true) };
            inside.insert(out.clone(), Val::Text(vec![Piece::Before(before)]));
            let mut known = facts.clone();
            known.pins.push((index, place * step));
            known.pins.push((len, count * step));
            let Exit::Fell(after) = self.run(body, inside, &known)? else {
                return Err("a loop that returns".to_string());
            };
            let Val::Text(text) = after[out].clone() else {
                return Err("a loop that starts its text again".to_string());
            };
            match text.split_first() {
                Some((Piece::Before(_), added)) if !added.contains(&Piece::Before(before)) => {
                    Ok((added.to_vec(), after))
                }
                _ => Err("a loop that does not add to the end of its text".to_string()),
            }
        };
        let (first, after) = pass(0.0, 3.0, &env)?;
        let mut later = env.clone();
        for name in &others {
            later.insert(name.clone(), after[name].clone());
        }
        let (middle, again) = pass(1.0, 3.0, &later)?;
        if let Some(name) = others.iter().find(|name| again[*name] != later[*name]) {
            return Err(format!(
                "the loop carries '{name}' from one item to the next"
            ));
        }
        let (last, _) = pass(2.0, 3.0, &later)?;
        let (only, _) = pass(0.0, 1.0, &env)?;
        let between = if first == middle && middle == last && last == only {
            Some(String::new())
        } else if only == first && middle == last && middle.ends_with(&only) {
            only_text(&middle[..middle.len() - only.len()])
        } else if only == last && first == middle && middle.starts_with(&only) {
            only_text(&middle[only.len()..])
        } else {
            None
        };
        let Some(between) = between else {
            return Err("the first or last item is written in a way of its own".to_string());
        };
        let mut whole = before;
        whole.push(Piece::Rep(Box::new(Rep {
            source: key,
            vars,
            index,
            between,
            item: only,
        })));
        let mut env = env;
        env.insert(out.clone(), Val::Text(whole));
        for name in others {
            env.remove(&name);
        }
        Ok(env)
    }

    fn steps(
        &mut self,
        condition: &Expr,
        body: &Block,
        rest: &[(usize, Stmt)],
        env: Env,
        facts: &Facts,
        line: usize,
    ) -> Made<Exit> {
        let mut names = Vec::new();
        assigned(body, &mut names);
        let zero = self.terms.num(0.0);
        let Some((cursor, step)) = names.iter().find_map(|name| {
            let starts = env.get(name) == Some(&Val::Term(zero));
            step_of(body, name)
                .filter(|_| starts)
                .map(|step| (name.clone(), step))
        }) else {
            return Err("a while loop that does not walk from 0 in equal steps".to_string());
        };
        let probe = self.terms.var(&format!("i#probe#{line}"), Type::Number);
        let mut inside = env.clone();
        inside.insert(cursor.clone(), Val::Term(probe));
        let test = self.term(condition, &inside, facts)?;
        let mut stack = vec![test];
        let mut source = None;
        while let Some(id) = stack.pop() {
            match self.terms.node(id) {
                Node::Method(target, name, _) if name == "len" => source = Some(*target),
                _ => stack.extend(self.terms.children(id)),
            }
        }
        let source = source.ok_or("a while loop that does not end at a length")?;
        let len = self.method(source, "len");
        let far = 4 * step;
        let mut goes = |place: usize, left: usize| {
            let pins = [(probe, place as f64), (len, (place + left) as f64)];
            let pinned = self.terms.with(test, &pins);
            *self.terms.node(pinned) == Node::Bool(true)
        };
        let least = (0..=2 * step + 2).find(|&left| goes(0, left)).unwrap_or(0);
        let steady = (0..=3 * step + 2)
            .all(|left| goes(0, left) == (left >= least) && goes(far, left) == (left >= least));
        if !steady || least < step {
            return Err("a while loop with an end that is not a number of items left".to_string());
        }
        let (index, vars) = self.places(source, step, line);
        let mut env = env;
        env.insert(cursor.clone(), Val::Term(index));
        self.used.insert("loop");
        let key = if least > 1 {
            self.terms.make(Node::Front(source))
        } else {
            source
        };
        let mut env = self.repeat(source, key, index, vars, Some(&cursor), body, env, facts)?;
        let end = self
            .terms
            .var(&format!("end#{source}#{line}"), Type::Number);
        env.insert(cursor, Val::Term(end));
        let mut branches = Vec::new();
        for left in 0..least {
            let vars = self.items_at(source, end, left, &format!("left#{source}#{line}"));
            let tests = if least > 1 {
                vec![Test::Left(source, vars)]
            } else {
                Vec::new()
            };
            let mut known = Self::knowing(facts, &tests);
            known.pins.push((end, far as f64));
            known.pins.push((len, (far + left) as f64));
            match self.run(rest, env.clone(), &known)? {
                Exit::Returned(value) => branches.push((tests, value)),
                Exit::Fell(_) => return Err("a while loop inside a branch".to_string()),
            }
        }
        if least > 1 {
            self.used.insert("rest of a loop");
        }
        Ok(Exit::Returned(self.join(branches, facts)?))
    }

    fn term(&mut self, e: &Expr, env: &Env, facts: &Facts) -> Made<Id> {
        match self.eval(e, env, facts)? {
            Val::Term(id) => Ok(id),
            Val::Text(text) => match only_text(&text) {
                Some(text) => Ok(self.terms.text(&text)),
                None => Err("a decision about text that was already written".to_string()),
            },
            _ => Err("a list or a function where a value is needed".to_string()),
        }
    }

    fn eval(&mut self, e: &Expr, env: &Env, facts: &Facts) -> Made<Val> {
        Ok(match e {
            Expr::Line(_, inner) => self.eval(inner, env, facts)?,
            Expr::Number(n) => Val::Term(self.terms.num(*n)),
            Expr::Str(text) => Val::Term(self.terms.text(text)),
            Expr::Bool(b) => Val::Term(self.terms.make(Node::Bool(*b))),
            Expr::None => Val::Term(
                self.terms
                    .constant(&khipu::interpreter::Value::None)
                    .unwrap(),
            ),
            Expr::Template(parts) => {
                let mut out = Vec::new();
                for part in parts {
                    let value = self.eval(part, env, facts)?;
                    out.extend(self.text(&value, facts)?);
                }
                Val::Text(out)
            }
            Expr::Variable(name) => {
                if let Some(value) = env.get(name) {
                    value.clone()
                } else if let Some(Expr::Function { params, body, .. }) =
                    self.terms.functions.get(name)
                {
                    let (params, body) = (params.clone(), body.clone());
                    Val::Func(Rc::new(Function {
                        params,
                        body,
                        env: Env::new(),
                    }))
                } else {
                    let value = self
                        .terms
                        .run(name)
                        .and_then(|value| self.terms.constant(&value));
                    Val::Term(value.ok_or_else(|| format!("'{name}' is not a constant"))?)
                }
            }
            Expr::List(items) => {
                let mut found = Vec::new();
                for item in items {
                    found.push(self.eval(item, env, facts)?);
                }
                let ids: Option<Vec<Id>> = found
                    .iter()
                    .map(|item| match item {
                        Val::Term(id) if self.terms.is_const(*id) => Some(*id),
                        _ => None,
                    })
                    .collect();
                match ids {
                    Some(ids) => Val::Term(self.terms.make(Node::List(ids))),
                    None => Val::List(found),
                }
            }
            Expr::Function { params, body, .. } => Val::Func(Rc::new(Function {
                params: params.clone(),
                body: body.clone(),
                env: env.clone(),
            })),
            Expr::Field(target, name, _) => {
                let target = self.term(target, env, facts)?;
                Val::Term(self.terms.make(Node::Field(target, name.clone())))
            }
            Expr::Index(target, at) => {
                let (target, at) = (self.term(target, env, facts)?, self.term(at, env, facts)?);
                Val::Term(self.terms.make(Node::Index(target, at)))
            }
            Expr::Negate(inner) => {
                let inner = self.term(inner, env, facts)?;
                Val::Term(self.terms.make(Node::Neg(inner)))
            }
            Expr::Not(inner) => {
                let inner = self.term(inner, env, facts)?;
                Val::Term(self.terms.make(Node::Not(inner)))
            }
            Expr::Binary(a, Op::Coalesce, b) => {
                let a = self.term(a, env, facts)?;
                let missing = self.is_none(a);
                match self.decide(missing, facts) {
                    Some(true) => self.eval(b, env, facts)?,
                    Some(false) => Val::Term(a),
                    None if !matches!(self.terms.ty(a), Type::Optional(_)) => Val::Term(a),
                    None => {
                        let b = self.eval(b, env, facts)?;
                        let branches = vec![
                            (vec![Test::Holds(missing, true)], b),
                            (vec![Test::Holds(missing, false)], Val::Term(a)),
                        ];
                        self.join(branches, facts)?
                    }
                }
            }
            Expr::Binary(a, op, b) => {
                let left = self.eval(a, env, facts)?;
                let right = self.eval(b, env, facts)?;
                if matches!(op, Op::Add) && (self.is_text(&left) || self.is_text(&right)) {
                    let mut out = self.text(&left, facts)?;
                    out.extend(self.text(&right, facts)?);
                    return Ok(Val::Text(out));
                }
                if let (Op::Equal | Op::NotEqual, Val::Text(text)) = (op, &left)
                    && right == Val::Term(self.terms.text(""))
                {
                    let known =
                        filled(text).ok_or("whether the text so far is empty is not known")?;
                    let holds = known == matches!(op, Op::NotEqual);
                    return Ok(Val::Term(self.terms.make(Node::Bool(holds))));
                }
                let (Val::Term(left), Val::Term(right)) = (left, right) else {
                    return Err("an operator on text that was already written".to_string());
                };
                Val::Term(self.terms.make(Node::Bin(left, sign(*op), right)))
            }
            Expr::Match(subject, arms) => {
                let subject = self.term(subject, env, facts)?;
                let mut branches = Vec::new();
                for (tests, bound, body) in self.arms(subject, arms)? {
                    let ArmBody::Expr(body) = body else {
                        return Err("a match that gives nothing".to_string());
                    };
                    let mut inside = env.clone();
                    inside.extend(bound);
                    let known = Self::knowing(facts, &tests);
                    let value = self.eval(&body, &inside, &known)?;
                    branches.push((tests, value));
                }
                self.join(branches, facts)?
            }
            Expr::Call(callee, args) => return self.call(plain(callee), args, env, facts),
            _ => return Err("an expression the method does not read".to_string()),
        })
    }

    fn call(&mut self, callee: &Expr, args: &[Expr], env: &Env, facts: &Facts) -> Made<Val> {
        let mut values = Vec::new();
        for arg in args {
            values.push(self.eval(arg, env, facts)?);
        }
        let terms: Option<Vec<Id>> = values
            .iter()
            .map(|value| match value {
                Val::Term(id) => Some(*id),
                _ => None,
            })
            .collect();
        if let Expr::Field(target, name, _) = callee {
            if matches!(plain(target), Expr::Variable(owner) if owner == "Math")
                && let Some((first, rest)) = terms.as_ref().and_then(|terms| terms.split_first())
            {
                let node = Node::Method(*first, name.clone(), rest.to_vec());
                return Ok(Val::Term(self.terms.make(node)));
            }
            let target = self.eval(target, env, facts)?;
            return self.on(target, name, &values, terms, facts);
        }
        let Expr::Variable(name) = callee else {
            return Err("a call of something that is not a name".to_string());
        };
        if let Some(Val::Func(function)) = env.get(name).cloned() {
            return self.apply(&function, values, facts);
        }
        if !self.terms.functions.contains_key(name) {
            if let (Some(Val::Text(_)), "len") = (values.first(), name.as_str()) {
                return self.on(values[0].clone(), name, &[], Some(Vec::new()), facts);
            }
            let terms = terms.ok_or_else(|| format!("'{name}' of a text already written"))?;
            return Ok(Val::Term(self.terms.make(Node::Fn(name.clone(), terms))));
        }
        self.function(name, values, terms, facts)
    }

    fn function(
        &mut self,
        name: &str,
        values: Vec<Val>,
        terms: Option<Vec<Id>>,
        facts: &Facts,
    ) -> Made<Val> {
        let Some(Expr::Function {
            params,
            body,
            returns,
            ..
        }) = self.terms.functions.get(name).cloned()
        else {
            return Err(format!("'{name}' is not a function"));
        };
        let whole = terms.clone().map(|terms| Node::Fn(name.to_string(), terms));
        if let Some(terms) = &terms
            && terms.iter().all(|&id| self.terms.is_const(id))
        {
            let made = self.terms.make(whole.clone().unwrap());
            if self.terms.is_const(made) {
                return Ok(Val::Term(made));
            }
        }
        let gives_text = returns == Some(Type::Str);
        if self.reaches(name, name) {
            return match (gives_text, terms.as_deref(), whole) {
                (true, Some(&[input]), _) => {
                    self.waiting.push(name.to_string());
                    self.used.insert("recursion");
                    Ok(Val::Text(vec![Piece::Call(name.to_string(), input)]))
                }
                (false, _, Some(whole)) => Ok(Val::Term(self.terms.make(whole))),
                _ => Err(format!("'{name}' calls itself and has more than one input")),
            };
        }
        let made = self.apply(
            &Function {
                params,
                body,
                env: Env::new(),
            },
            values,
            facts,
        );
        match (made, whole) {
            (Err(_), Some(whole)) if !gives_text => Ok(Val::Term(self.terms.make(whole))),
            (made, _) => made,
        }
    }

    fn reaches(&self, from: &str, goal: &str) -> bool {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from.to_string()];
        while let Some(name) = stack.pop() {
            let Some(function) = self.terms.functions.get(&name) else {
                continue;
            };
            let shown = format!("{function:?}");
            for other in self.terms.functions.keys() {
                if shown.contains(&format!("Variable({})", quoted(other))) {
                    if other == goal {
                        return true;
                    }
                    if seen.insert(other.clone()) {
                        stack.push(other.clone());
                    }
                }
            }
        }
        false
    }

    fn apply(&mut self, function: &Function, args: Vec<Val>, facts: &Facts) -> Made<Val> {
        if function.params.len() != args.len() {
            return Err("a call with another number of arguments".to_string());
        }
        let mut env = function.env.clone();
        env.extend(function.params.iter().cloned().zip(args));
        match self.run(&function.body, env, facts)? {
            Exit::Returned(value) => Ok(value),
            Exit::Fell(_) => Err("a function that gives nothing".to_string()),
        }
    }

    fn on(
        &mut self,
        target: Val,
        name: &str,
        args: &[Val],
        terms: Option<Vec<Id>>,
        facts: &Facts,
    ) -> Made<Val> {
        match (&target, name, args) {
            (Val::Term(id), "to_string", []) if *self.terms.ty(*id) != Type::Bytes => {
                return Ok(Val::Text(self.text(&target, facts)?));
            }
            (Val::Text(text), "len", []) => {
                let known = filled(text).ok_or("whether the text so far is empty is not known")?;
                let zero = self.terms.num(0.0);
                return Ok(Val::Term(if known { self.long } else { zero }));
            }
            (Val::Text(text), _, _) => {
                let args = terms.ok_or("a method with a text already written")?;
                return Ok(Val::Text(self.changed(text, name, &args)?));
            }
            (Val::Term(source), "map", [function]) => {
                let Val::Func(function) = function else {
                    return Err("map without a function".to_string());
                };
                let line = function.body.first().map_or(0, |(line, _)| *line);
                let (index, vars) = self.places(*source, 1, line);
                let recursive = self
                    .terms
                    .functions
                    .iter()
                    .find(|(_, known)| {
                        matches!(known, Expr::Function { body, .. }
                            if Arc::ptr_eq(body, &function.body))
                    })
                    .map(|(name, _)| name.clone());
                let args = vec![Val::Term(vars[0])];
                let made = match recursive {
                    Some(name) => self.function(&name, args, Some(vec![vars[0]]), facts)?,
                    None => self.apply(function, args, facts)?,
                };
                let item = self.text(&made, facts)?;
                self.used.insert("loop");
                let between = String::new();
                return Ok(Val::Mapped(Box::new(Rep {
                    source: *source,
                    vars,
                    index,
                    between,
                    item,
                })));
            }
            (Val::Mapped(rep), "join", [between]) => {
                let between = self.text(between, facts)?;
                let between = only_text(&between).ok_or("a join with text that changes")?;
                return Ok(Val::Text(vec![Piece::Rep(Box::new(Rep {
                    between,
                    ..(**rep).clone()
                }))]));
            }
            (Val::Term(source), "join", [between])
                if *self.terms.ty(*source) == Type::List(Box::new(Type::Str))
                    && !self.terms.is_const(*source) =>
            {
                let between = self.text(between, facts)?;
                let between = only_text(&between).ok_or("a join with text that changes")?;
                let (index, vars) = self.places(*source, 1, 0);
                let item = vec![Piece::Str(vars[0])];
                self.used.insert("loop");
                let rep = Rep {
                    source: *source,
                    vars,
                    index,
                    between,
                    item,
                };
                return Ok(Val::Text(vec![Piece::Rep(Box::new(rep))]));
            }
            (Val::List(items), "join", [between]) => {
                let between = self.text(between, facts)?;
                let mut out = Vec::new();
                for (at, item) in items.iter().enumerate() {
                    if at > 0 {
                        out.extend(between.iter().cloned());
                    }
                    out.extend(self.text(item, facts)?);
                }
                return Ok(Val::Text(out));
            }
            _ => {}
        }
        let (Val::Term(target), Some(terms)) = (target, terms) else {
            return Err(format!("the method '{name}' here"));
        };
        Ok(Val::Term(self.terms.make(Node::Method(
            target,
            name.to_string(),
            terms,
        ))))
    }

    fn changed(&mut self, text: &[Piece], name: &str, args: &[Id]) -> Made<Text> {
        let mut one = |text: &str| -> Made<String> {
            let target = self.terms.text(text);
            let made = self
                .terms
                .make(Node::Method(target, name.to_string(), args.to_vec()));
            match self.terms.node(made) {
                Node::Str(text) => Ok(text.clone()),
                _ => Err(format!("the method '{name}' on text already written")),
            }
        };
        if !matches!(name, "upper" | "lower" | "to_string") && text.len() != 1 {
            return Err(format!("the method '{name}' on text already written"));
        }
        let mut out = Vec::new();
        for piece in text {
            out.push(match piece {
                Piece::Lit(text) => Piece::Lit(one(text)?),
                Piece::Entry(options, at) => {
                    let options: Made<Vec<String>> = options.iter().map(|o| one(o)).collect();
                    Piece::Entry(options?, *at)
                }
                Piece::Show(id) if matches!(name, "upper" | "lower" | "to_string") => {
                    Piece::Show(*id)
                }
                other if name == "to_string" => other.clone(),
                _ => return Err(format!("the method '{name}' on text already written")),
            });
        }
        Ok(out)
    }
}

fn kept(outer: &Env, after: Env, body: &Block) -> Env {
    let own: Vec<&String> = body
        .iter()
        .filter_map(|(_, stmt)| match stmt {
            Stmt::Let(name, ..) => Some(name),
            _ => None,
        })
        .collect();
    after
        .into_iter()
        .filter(|(name, _)| outer.contains_key(name))
        .map(|(name, value)| {
            let value = if own.contains(&&name) {
                outer[&name].clone()
            } else {
                value
            };
            (name, value)
        })
        .collect()
}
