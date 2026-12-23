use std::collections::{BTreeMap, BTreeSet, HashMap};

use khipu::interpreter::Value;
use khipu::parser::{Expr, Op, Parser, Stmt, Type, requirements};

use crate::grammar::{Branch, Grammar, Piece, Rep, Test, Text};
use crate::term::{Id, Node, number, quoted};

const BASICS: &str = include_str!("basics.kp");
const LARGEST: f64 = 4_503_599_627_370_496.0;
const SAMPLES: usize = 24;
const POINTS: usize = 80;

type Made<T> = Result<T, String>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Start {
    Lit(String),
    Digit,
    Any,
    End,
}

#[derive(Clone, Default)]
struct Scope {
    bound: HashMap<Id, String>,
    tests: Vec<Test>,
}

#[derive(Clone)]
struct Step {
    part: String,
    told: Id,
    even: Option<(Option<f64>, f64)>,
    size: Option<f64>,
}

#[derive(Clone)]
struct Plan {
    low: f64,
    high: f64,
    steps: Vec<Step>,
    checks: Vec<(String, Id)>,
}

pub struct Reader<'a> {
    grammar: &'a mut Grammar,
    lines: Vec<String>,
    depth: usize,
    names: usize,
    parts: Vec<String>,
    literals: BTreeMap<String, String>,
    follows: HashMap<String, BTreeSet<Start>>,
    plans: HashMap<(Vec<Id>, Vec<Id>), Made<Plan>>,
    limits: (f64, f64),
    bisect: bool,
    notes: BTreeSet<String>,
    rng: u64,
}

type Done<'d> = &'d mut dyn FnMut(&mut Reader, Scope) -> Made<()>;

pub fn reader(
    grammar: &mut Grammar,
    writer: &str,
    bisect: bool,
) -> Made<(String, BTreeSet<String>)> {
    let Some(Expr::Function {
        params,
        param_types,
        body,
        ..
    }) = grammar.terms.functions.get(writer).cloned()
    else {
        return Err("no such function".to_string());
    };
    let needs: Vec<String> = requirements(&body)
        .iter()
        .map(|text| {
            text.split_once("requires ")
                .map_or(text.as_str(), |(_, rest)| rest)
                .to_string()
        })
        .collect();
    let mut made = Reader {
        grammar,
        lines: Vec::new(),
        depth: 0,
        names: 0,
        parts: Vec::new(),
        literals: BTreeMap::new(),
        follows: HashMap::from([(writer.to_string(), BTreeSet::from([Start::End]))]),
        plans: HashMap::new(),
        limits: limits(&params[0], &needs),
        bisect,
        notes: BTreeSet::new(),
        rng: 0x9e37_79b9_7f4a_7c15,
    };
    made.learn_follows();
    let names: Vec<String> = made.grammar.rules.keys().cloned().collect();
    for name in names {
        if let Err(error) = made.rule(&name) {
            let notes: Vec<String> = made.notes.iter().cloned().collect();
            return Err([vec![error], notes].concat().join("; "));
        }
    }
    let short = writer.trim_start_matches("write_");
    let (param, ty) = (&params[0], param_types[0].as_ref().unwrap());
    let given = match ty {
        Type::Optional(_) => ty.to_string(),
        ty => format!("{ty}?"),
    };
    let mut out = BASICS.to_string();
    out.push('\n');
    for (text, name) in &made.literals {
        let letters: Vec<String> = text.chars().map(|c| literal(&c.to_string())).collect();
        out.push_str(&format!("let {name} = [{}]\n", letters.join(", ")));
    }
    let body = made.lines.join("\n");
    for (at, part) in made.parts.iter().enumerate() {
        if ["(", ","]
            .iter()
            .all(|end| !body.contains(&format!("back_part_{at}{end}")))
        {
            continue;
        }
        out.push_str(&format!("\n{part}"));
    }
    out.push_str(&format!("\n{body}\n"));
    let needs: String = needs
        .iter()
        .map(|need| format!("    if !({need}) {{\n        return none\n    }}\n"))
        .collect();
    out.push_str(&format!(
        "\nfn alone_{short}(text: string) -> {given} {{\n    let chars = text.chars()\n    let s = BackSource {{ chars: chars, size: chars.len(), at: 0, bad: false }}\n    let {param}: any = back_{writer}(s)\n    if s.bad || s.at != s.size {{\n        return none\n    }}\n{needs}    return {param}\n}}\n"
    ));
    out.push_str(&format!(
        "\nfn read_{short}(text: string) -> {given} {{\n    let found: any = alone_{short}(text)\n    if found == none || {writer}(found) != text {{\n        return none\n    }}\n    return found\n}}\n"
    ));
    Ok((out, made.notes))
}

fn literal(text: &str) -> String {
    if text.contains(['\r', '\0']) {
        let bytes: Vec<String> = text.bytes().map(|byte| byte.to_string()).collect();
        format!("(bytes([{}]).to_string() ?? \"\")", bytes.join(", "))
    } else {
        quoted(text)
    }
}

fn limits(param: &str, needs: &[String]) -> (f64, f64) {
    let mut found = (-LARGEST, LARGEST);
    let mut stack: Vec<Expr> = needs
        .iter()
        .filter_map(|need| Parser::parse(need).ok())
        .filter_map(|program| match program.into_iter().next() {
            Some((_, Stmt::Expr(e))) => Some(e),
            _ => None,
        })
        .collect();
    while let Some(e) = stack.pop() {
        match e {
            Expr::Line(_, inner) => stack.push(*inner),
            Expr::Binary(a, Op::And, b) => stack.extend([*a, *b]),
            Expr::Binary(a, op, b) => {
                let bare = |e: Expr| match e {
                    Expr::Line(_, inner) => *inner,
                    e => e,
                };
                if let (Expr::Variable(name), Expr::Number(n)) = (bare(*a), bare(*b))
                    && name == param
                {
                    match op {
                        Op::GreaterEqual => found.0 = found.0.max(n.ceil()),
                        Op::Greater => found.0 = found.0.max(n.floor() + 1.0),
                        Op::LessEqual => found.1 = found.1.min(n.floor()),
                        Op::Less => found.1 = found.1.min(n.ceil() - 1.0),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    found
}

impl Reader<'_> {
    fn say(&mut self, line: &str) {
        self.lines
            .push(format!("{}{line}", "    ".repeat(self.depth)));
    }

    fn open(&mut self, line: &str) {
        self.say(line);
        self.depth += 1;
    }

    fn close(&mut self) {
        self.depth -= 1;
        self.say("}");
    }

    fn fresh(&mut self, what: &str) -> String {
        self.names += 1;
        format!("{what}_{}", self.names)
    }

    fn below(&mut self, n: f64) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        ((self.rng >> 11) as f64 / (1u64 << 53) as f64 * n).floor()
    }

    fn starts(&self, text: &[Piece], follow: &BTreeSet<Start>, deep: usize) -> BTreeSet<Start> {
        let Some((piece, rest)) = text.split_first() else {
            return follow.clone();
        };
        if deep == 0 {
            return BTreeSet::from([Start::Any]);
        }
        match piece {
            Piece::Lit(first) => {
                let mut whole = first.clone();
                for piece in rest {
                    match piece {
                        Piece::Lit(more) => whole.push_str(more),
                        _ => break,
                    }
                }
                BTreeSet::from([Start::Lit(whole)])
            }
            Piece::Show(_) => BTreeSet::from([Start::Digit]),
            Piece::Str(id) if self.grammar.terms.letters.contains(id) => {
                BTreeSet::from([Start::Any])
            }
            Piece::Str(_) => {
                let mut found = self.starts(rest, follow, deep);
                found.insert(Start::Any);
                found
            }
            Piece::Entry(options, _) => options
                .iter()
                .map(|option| Start::Lit(option.clone()))
                .collect(),
            Piece::Alt(branches) => branches
                .iter()
                .flat_map(|branch| {
                    let mut whole = branch.text.clone();
                    whole.extend(rest.iter().cloned());
                    self.starts(&whole, follow, deep)
                })
                .collect(),
            Piece::Rep(rep) => {
                let after = self.starts(rest, follow, deep);
                let mut found = self.starts(&rep.item, &after, deep);
                found.extend(after);
                found
            }
            Piece::Call(name, _) => {
                let after = self.starts(rest, follow, deep);
                self.starts(&self.grammar.rules[name].text, &after, deep - 1)
            }
            Piece::Before(_) => unreachable!(),
        }
    }

    fn inside(&self, rep: &Rep, after: &BTreeSet<Start>) -> BTreeSet<Start> {
        let mut found = if rep.between.is_empty() {
            self.starts(&rep.item, after, 4)
        } else {
            BTreeSet::from([Start::Lit(rep.between.clone())])
        };
        found.extend(after.iter().cloned());
        found
    }

    fn learn_follows(&mut self) {
        for _ in 0..4 {
            let rules: Vec<(String, Text)> = self
                .grammar
                .rules
                .iter()
                .map(|(name, rule)| (name.clone(), rule.text.clone()))
                .collect();
            for (name, text) in rules {
                let follow = self.follows.get(&name).cloned().unwrap_or_default();
                self.walk(&text, &follow);
            }
        }
    }

    fn walk(&mut self, text: &[Piece], follow: &BTreeSet<Start>) {
        for (at, piece) in text.iter().enumerate() {
            let after = self.starts(&text[at + 1..], follow, 4);
            match piece {
                Piece::Call(name, _) => {
                    self.follows.entry(name.clone()).or_default().extend(after);
                }
                Piece::Alt(branches) => {
                    for branch in branches {
                        self.walk(&branch.text, &after);
                    }
                }
                Piece::Rep(rep) => {
                    let inner = self.inside(rep, &after);
                    self.walk(&rep.item, &inner);
                }
                _ => {}
            }
        }
    }

    fn letters_of(&mut self, text: &str) -> String {
        let next = format!("back_text_{}", self.literals.len());
        self.literals
            .entry(text.to_string())
            .or_insert(next)
            .clone()
    }

    fn can(&mut self, starts: &BTreeSet<Start>) -> String {
        if starts.contains(&Start::Any) && starts.contains(&Start::End) {
            return "true".to_string();
        }
        if starts.contains(&Start::Any) {
            return "s.at < s.size".to_string();
        }
        let mut found = Vec::new();
        let mut single = String::new();
        for start in starts {
            match start {
                Start::Lit(text) if text.chars().count() == 1 => single.push_str(text),
                Start::Lit(text) => {
                    let name = self.letters_of(text);
                    found.push(format!("back_is(s, {name})"));
                }
                Start::Digit => found.push("back_digit(s)".to_string()),
                Start::End => found.push("s.at == s.size".to_string()),
                Start::Any => {}
            }
        }
        if single.chars().count() == 1 {
            found.insert(
                0,
                format!("s.at < s.size && s.chars[s.at] == {}", literal(&single)),
            );
        } else if !single.is_empty() {
            found.insert(
                0,
                format!(
                    "s.at < s.size && ({}).contains(s.chars[s.at])",
                    literal(&single)
                ),
            );
        }
        found.join(" || ")
    }

    fn rule(&mut self, name: &str) -> Made<()> {
        let rule = &self.grammar.rules[name];
        let (param, text) = (rule.param, rule.text.clone());
        let follow = self.follows.get(name).cloned().unwrap_or_default();
        self.open(&format!("fn back_{name}(s: BackSource) -> any {{"));
        self.say("let found: any = none");
        self.seq(
            &text,
            &follow,
            Scope::default(),
            &mut |reader, mut scope| {
                let value = reader.solve(param, &mut scope)?;
                reader.say(&format!("found = {value}"));
                reader.check(&scope);
                Ok(())
            },
        )?;
        self.say("return found");
        self.close();
        self.lines.push(String::new());
        Ok(())
    }

    fn then(
        &mut self,
        rest: &[Piece],
        follow: &BTreeSet<Start>,
        scope: Scope,
        done: Done,
    ) -> Made<()> {
        self.open("if !s.bad {");
        self.seq(rest, follow, scope, done)?;
        self.close();
        Ok(())
    }

    fn bind(&mut self, scope: &mut Scope, id: Id, name: String) {
        if self.grammar.terms.is_const(id) {
            return;
        }
        if let Some(known) = self.grammar.terms.show(id, &scope.bound) {
            self.open(&format!("if {known} != {name} {{"));
            self.say("s.bad = true");
            self.close();
        } else {
            scope.bound.insert(id, name);
        }
    }

    fn seq(
        &mut self,
        text: &[Piece],
        follow: &BTreeSet<Start>,
        mut scope: Scope,
        done: Done,
    ) -> Made<()> {
        let Some((piece, rest)) = text.split_first() else {
            return done(self, scope);
        };
        match piece {
            Piece::Lit(first) => {
                let mut whole = first.clone();
                let mut skip = 0;
                while let Some(Piece::Lit(more)) = rest.get(skip) {
                    whole.push_str(more);
                    skip += 1;
                }
                if whole.is_empty() {
                    return self.seq(&rest[skip..], follow, scope, done);
                }
                if whole.chars().count() == 1 {
                    self.say(&format!("back_one(s, {})", literal(&whole)));
                } else {
                    let name = self.letters_of(&whole);
                    self.say(&format!("back_all(s, {name})"));
                }
                self.then(&rest[skip..], follow, scope, done)
            }
            Piece::Show(id) => {
                let name = self.fresh("n");
                self.say(&format!("let {name} = back_number(s)"));
                self.bind(&mut scope, *id, name);
                self.then(rest, follow, scope, done)
            }
            Piece::Entry(options, id) => {
                let name = self.fresh("k");
                if options.iter().all(|option| option.chars().count() == 1) {
                    self.say(&format!(
                        "let {name} = back_mark(s, {})",
                        literal(&options.concat())
                    ));
                } else {
                    let lists: Vec<String> = options
                        .iter()
                        .map(|option| self.letters_of(option))
                        .collect();
                    self.say(&format!(
                        "let {name} = back_entry(s, [{}])",
                        lists.join(", ")
                    ));
                }
                self.bind(&mut scope, *id, name);
                self.then(rest, follow, scope, done)
            }
            Piece::Str(id) if self.grammar.terms.letters.contains(id) => {
                let name = self.fresh("c");
                self.say(&format!("let {name} = back_letter(s)"));
                self.bind(&mut scope, *id, name);
                self.then(rest, follow, scope, done)
            }
            Piece::Str(id) => {
                let after = self.starts(rest, follow, 4);
                let what = self.grammar.terms.named(*id);
                if after.contains(&Start::Any) {
                    return Err(format!("nothing in the text tells where {what} ends"));
                }
                self.notes
                    .insert(format!("{what} ends at the first {}", told(&after)));
                let from = self.fresh("from");
                let name = self.fresh("t");
                let stop = self.can(&after);
                self.say(&format!("let {from} = s.at"));
                self.open(&format!("while s.at < s.size && !({stop}) {{"));
                self.say("s.at = s.at + 1");
                self.close();
                self.say(&format!("let {name} = back_cut(s, {from})"));
                self.bind(&mut scope, *id, name);
                self.then(rest, follow, scope, done)
            }
            Piece::Call(called, id) => {
                let name = self.fresh("v");
                self.say(&format!("let {name} = back_{called}(s)"));
                self.bind(&mut scope, *id, name);
                self.then(rest, follow, scope, done)
            }
            Piece::Alt(branches) => {
                let after = self.starts(rest, follow, 4);
                self.alt(branches, &after, &mut scope)?;
                self.then(rest, follow, scope, done)
            }
            Piece::Rep(rep) => {
                let after = self.starts(rest, follow, 4);
                self.rep(rep, &after, &mut scope)?;
                self.then(rest, follow, scope, done)
            }
            Piece::Before(_) => unreachable!(),
        }
    }

    fn rep(&mut self, rep: &Rep, after: &BTreeSet<Start>, scope: &mut Scope) -> Made<()> {
        let list = self.fresh("items");
        let more = self.fresh("more");
        let from = self.fresh("from");
        let index = self.fresh("i");
        let stop = self.can(after);
        self.say(&format!("let {list}: list = []"));
        self.say(&format!("let {index} = 0"));
        if after.contains(&Start::Any) || rep.between.is_empty() {
            self.say(&format!("let {more} = true"));
        } else {
            self.say(&format!("let {more} = !({stop})"));
        }
        self.open(&format!("while {more} {{"));
        self.say(&format!("let {from} = s.at"));
        if !rep.between.is_empty() {
            let between = self.letters_of(&rep.between);
            self.open(&format!("if {index} > 0 {{"));
            self.say(&format!("back_all(s, {between})"));
            self.close();
        }
        let inner = self.inside(rep, after);
        let mut start = scope.clone();
        start.bound.insert(rep.index, index.clone());
        let step = rep.vars.len();
        let one_letter = match self.grammar.terms.node(rep.source) {
            Node::Method(target, name, _) if name == "to_bytes" => {
                self.grammar.terms.letters.contains(target)
            }
            _ => false,
        };
        self.open("if !s.bad {");
        self.seq(&rep.item, &inner, start, &mut |reader, mut scope| {
            let mut values = Vec::new();
            for &var in &rep.vars {
                values.push(reader.solve(var, &mut scope)?);
            }
            reader.check(&scope);
            reader.open("if !s.bad {");
            for value in values {
                reader.say(&format!("push({list}, {value})"));
            }
            reader.say(&format!("{index} = {index} + {step}"));
            if one_letter {
                reader.grammar.used.insert("text from its bytes");
                reader.open(&format!("if {index} == back_width({list}[0]) {{"));
                reader.say(&format!("{more} = false"));
                reader.close();
            }
            reader.close();
            Ok(())
        })?;
        self.close();
        let stuck = if rep.between.is_empty() {
            format!("s.bad || s.at == {from}")
        } else {
            "s.bad".to_string()
        };
        self.open(&format!("if {stuck} {{"));
        self.say("s.bad = false");
        self.say(&format!("s.at = {from}"));
        self.say(&format!("{more} = false"));
        self.close();
        self.close();
        let front = matches!(self.grammar.terms.node(rep.source), Node::Front(_));
        let value = match self.grammar.terms.kind(rep.source) {
            _ if front => list,
            Type::Bytes => format!("bytes({list})"),
            Type::Str => format!("{list}.join(\"\")"),
            _ => list,
        };
        let name = self.fresh("all");
        self.say(&format!("let {name} = {value}"));
        self.bind(scope, rep.source, name);
        Ok(())
    }

    fn subjects(&self, tests: &[Test]) -> Vec<Id> {
        let terms = &self.grammar.terms;
        let mut found = Vec::new();
        for test in tests {
            match test {
                Test::Is(subject, ..) | Test::Left(subject, _) => found.push(*subject),
                Test::Holds(id, _) => {
                    if let Node::Bin(a, "==", b) = terms.node(*id)
                        && terms.is_const(*b)
                    {
                        found.push(*a);
                    }
                    if matches!(terms.node(*id), Node::Var(_) | Node::Field(..)) {
                        found.push(*id);
                    }
                    let mut stack = vec![*id];
                    while let Some(id) = stack.pop() {
                        if let Node::Method(target, name, _) = terms.node(id)
                            && name == "len"
                        {
                            found.push(*target);
                        }
                        stack.extend(terms.children(id));
                    }
                }
            }
        }
        found
    }

    fn alt(&mut self, branches: &[Branch], after: &BTreeSet<Start>, scope: &mut Scope) -> Made<()> {
        let before = (self.lines.len(), self.names, self.depth);
        let mut ends = Vec::new();
        for branch in branches {
            let mut start = scope.clone();
            start.tests.extend(branch.tests.iter().cloned());
            let mut end = None;
            self.seq(&branch.text, after, start, &mut |_, scope| {
                end = Some(scope);
                Ok(())
            })?;
            ends.push(end.unwrap());
            self.lines.truncate(before.0);
            self.depth = before.2;
        }
        let mut wanted: BTreeSet<Id> = branches
            .iter()
            .flat_map(|branch| self.subjects(&branch.tests))
            .chain(ends.iter().flat_map(|end| end.bound.keys().copied()))
            .filter(|id| !scope.bound.contains_key(id))
            .collect();
        for id in wanted.clone() {
            for end in &ends {
                let mut end = end.clone();
                if let Err(error) = self.solve(id, &mut end) {
                    if matches!(self.grammar.terms.node(id), Node::Var(_) | Node::Field(..)) {
                        self.notes.insert(format!("in one branch {error}"));
                    }
                    wanted.remove(&id);
                    break;
                }
            }
        }
        self.lines.truncate(before.0);
        self.names = before.1;
        self.depth = before.2;
        for id in wanted.clone() {
            let others: HashMap<Id, String> = wanted
                .iter()
                .filter(|&&other| other != id)
                .map(|&other| (other, String::new()))
                .collect();
            if self.grammar.terms.show(id, &others).is_some() {
                wanted.remove(&id);
            }
        }
        let from = self.fresh("from");
        self.say(&format!("let {from} = s.at"));
        let names: Vec<(Id, String)> = wanted.iter().map(|&id| (id, self.fresh("m"))).collect();
        for (_, name) in &names {
            self.say(&format!("let {name}: any = none"));
        }
        let guards: Vec<BTreeSet<Start>> = branches
            .iter()
            .map(|branch| self.starts(&branch.text, after, 4))
            .collect();
        let outside = self.depth;
        for (at, branch) in branches.iter().enumerate() {
            if at > 0 {
                self.open("if s.bad {");
                self.say("s.bad = false");
                self.say(&format!("s.at = {from}"));
            }
            let guard = self.can(&guards[at]);
            let mut start = scope.clone();
            start.tests.extend(branch.tests.iter().cloned());
            if guard != "true" {
                self.open(&format!("if {guard} {{"));
            }
            let goals = names.clone();
            self.seq(&branch.text, after, start, &mut |reader, mut scope| {
                for (id, name) in &goals {
                    let value = reader.solve(*id, &mut scope)?;
                    reader.say(&format!("{name} = {value}"));
                }
                scope.tests = branch.tests.clone();
                reader.check(&scope);
                let next = reader.can(after);
                if next != "true" {
                    reader.open(&format!("if !s.bad && !({next}) {{"));
                    reader.say("s.bad = true");
                    reader.close();
                }
                Ok(())
            })?;
            if guard != "true" {
                self.depth -= 1;
                self.open("} else {");
                self.say("s.bad = true");
                self.close();
            }
        }
        while self.depth > outside {
            self.close();
        }
        scope.bound.extend(names);
        Ok(())
    }

    fn check(&mut self, scope: &Scope) {
        for test in &scope.tests {
            let Test::Holds(id, holds) = test else {
                continue;
            };
            let sure = match self.grammar.terms.node(*id) {
                Node::Bin(_, "==", b) => *holds && self.grammar.terms.is_const(*b),
                Node::Var(_) | Node::Field(..) => true,
                _ => false,
            };
            if !sure && let Some(shown) = self.grammar.terms.show(*id, &scope.bound) {
                let not = if *holds { "!" } else { "" };
                self.open(&format!("if !s.bad && {not}({shown}) {{"));
                self.say("s.bad = true");
                self.close();
            }
        }
    }

    fn solve(&mut self, id: Id, scope: &mut Scope) -> Made<String> {
        if let Some(shown) = self.grammar.terms.show(id, &scope.bound) {
            return Ok(shown);
        }
        for test in scope.tests.clone() {
            if let Some(value) = self.told_by(id, &test, scope)? {
                return Ok(value);
            }
        }
        let ty = self.grammar.terms.kind(id).clone();
        if let Type::Named(name) = &ty
            && let Some(decl) = self.grammar.terms.structs.get(name).cloned()
        {
            let mut fields = Vec::new();
            for (field, _) in &decl.fields {
                let part = self.grammar.terms.make(Node::Field(id, field.clone()));
                fields.push(format!("{field}: {}", self.solve(part, scope)?));
            }
            return Ok(format!("{name} {{ {} }}", fields.join(", ")));
        }
        if ty == Type::Str {
            let data =
                self.grammar
                    .terms
                    .make(Node::Method(id, "to_bytes".to_string(), Vec::new()));
            let letters =
                self.grammar
                    .terms
                    .make(Node::Method(id, "chars".to_string(), Vec::new()));
            if let Some(letters) = scope.bound.get(&letters) {
                return Ok(format!("{letters}.join(\"\")"));
            }
            let letter = self.grammar.terms.letters.contains(&id);
            let from = match scope.bound.get(&data) {
                Some(data) => Some(data.clone()),
                None if letter => {
                    let zero = self.grammar.terms.num(0.0);
                    let first = self.grammar.terms.make(Node::Index(data, zero));
                    self.grammar.terms.octets.insert(first);
                    self.narrow(first, scope)
                        .ok()
                        .map(|first| format!("bytes([{first}])"))
                }
                None => None,
            };
            if let Some(from) = from {
                self.grammar.used.insert("text from its bytes");
                let name = self.fresh("text");
                self.say(&format!("let {name} = back_text(s, {from})"));
                if letter {
                    self.open(&format!("if {name}.len() != 1 {{"));
                    self.say("s.bad = true");
                    self.close();
                }
                scope.bound.insert(id, name.clone());
                return Ok(name);
            }
        }
        if ty == Type::Number {
            return self.narrow(id, scope);
        }
        Err(format!(
            "nothing in the text tells {}",
            self.grammar.terms.named(id)
        ))
    }

    fn told_by(&mut self, id: Id, test: &Test, scope: &mut Scope) -> Made<Option<String>> {
        match test {
            Test::Holds(told, holds) if *told == id => Ok(Some(holds.to_string())),
            Test::Holds(told, holds) => {
                if let Node::Bin(a, "==", b) = self.grammar.terms.node(*told).clone()
                    && a == id
                    && *holds
                    && self.grammar.terms.is_const(b)
                {
                    return Ok(self.grammar.terms.show(b, &HashMap::new()));
                }
                let empty = match self.grammar.terms.ty(id) {
                    Type::Str => "\"\"",
                    Type::List(_) => "[]",
                    Type::Bytes => "bytes([])",
                    _ => return Ok(None),
                };
                let terms = &mut self.grammar.terms;
                let len = terms.make(Node::Method(id, "len".to_string(), Vec::new()));
                let mut with = |n: f64| {
                    let pinned = terms.with(*told, &[(len, n)]);
                    match terms.node(pinned) {
                        Node::Bool(known) => Some(*known),
                        _ => None,
                    }
                };
                let only = with(0.0) == Some(*holds)
                    && [1.0, 2.0, 3.0, 7.0]
                        .iter()
                        .all(|&n| with(n) == Some(!*holds));
                Ok(only.then(|| empty.to_string()))
            }
            Test::Is(subject, owner, variant, vars) if *subject == id => {
                let mut values = Vec::new();
                for &var in vars {
                    values.push(self.solve(var, scope)?);
                }
                Ok(Some(if values.is_empty() {
                    format!("{owner}.{variant}")
                } else {
                    format!("{owner}.{variant}({})", values.join(", "))
                }))
            }
            Test::Left(subject, vars) if *subject == id => {
                let front = self.grammar.terms.make(Node::Front(id));
                let Some(front) = scope.bound.get(&front).cloned() else {
                    return Ok(None);
                };
                let mut values = Vec::new();
                for &var in vars {
                    values.push(self.solve(var, scope)?);
                }
                let whole = format!("{front}.concat([{}])", values.join(", "));
                Ok(Some(match self.grammar.terms.ty(id) {
                    Type::Bytes => format!("bytes({whole})"),
                    Type::Str => format!("{whole}.join(\"\")"),
                    _ => whole,
                }))
            }
            _ => Ok(None),
        }
    }

    fn unknowns(&self, id: Id, scope: &Scope, found: &mut Vec<Id>) {
        let terms = &self.grammar.terms;
        if scope.bound.contains_key(&id) || terms.is_const(id) {
            return;
        }
        let inside = match terms.node(id) {
            Node::Var(_) | Node::Field(..) | Node::Index(..) => false,
            Node::Method(target, _, _) => {
                *terms.ty(*target) == Type::Number || *terms.ty(id) != Type::Number
            }
            _ => true,
        };
        if inside {
            for child in terms.children(id) {
                self.unknowns(child, scope, found);
            }
        } else if !found.contains(&id) {
            found.push(id);
        }
    }

    fn narrow(&mut self, id: Id, scope: &mut Scope) -> Made<String> {
        let lost = format!("nothing in the text tells {}", self.grammar.terms.named(id));
        let mut wanted = Vec::new();
        self.unknowns(id, scope, &mut wanted);
        let mut told: Vec<(Id, Vec<Id>)> = Vec::new();
        for &key in scope.bound.keys() {
            if *self.grammar.terms.kind(key) == Type::Number
                && !matches!(self.grammar.terms.node(key), Node::Var(_))
            {
                let mut without = scope.clone();
                without.bound.remove(&key);
                let mut inside = Vec::new();
                self.unknowns(key, &without, &mut inside);
                if !inside.is_empty() {
                    told.push((key, inside));
                }
            }
        }
        told.sort_by_key(|(key, _)| {
            let name = &scope.bound[key];
            name.rsplit('_')
                .next()
                .and_then(|n| n.parse::<usize>().ok())
        });
        let mut group = Vec::new();
        let mut size = 0;
        loop {
            for (_, inside) in &told {
                if inside
                    .iter()
                    .any(|one| wanted.contains(one) || group.contains(one))
                {
                    for &one in inside {
                        if !group.contains(&one) {
                            group.push(one);
                        }
                    }
                }
            }
            if group.len() == size {
                break;
            }
            size = group.len();
        }
        if wanted.is_empty() || wanted.iter().any(|one| !group.contains(one)) {
            return Err(lost);
        }
        let keys: Vec<Id> = told
            .iter()
            .filter(|(_, inside)| inside.iter().all(|one| group.contains(one)))
            .map(|(key, _)| *key)
            .collect();
        let plan = match self.plans.get(&(group.clone(), keys.clone())) {
            Some(plan) => plan.clone(),
            None => {
                let plan = self.plan(&group, &keys);
                self.plans
                    .insert((group.clone(), keys.clone()), plan.clone());
                plan
            }
        }?;
        self.grammar.used.insert("narrowing");
        let low = self.fresh("low");
        self.say(&format!("let {low} = {}", number(plan.low)));
        let mut high = None;
        let whole = plan.high - plan.low + 1.0;
        let mut size = Some(whole);
        for step in &plan.steps {
            let told = scope.bound[&step.told].clone();
            let top = match (&high, size) {
                (Some(high), _) => format!("{high}"),
                (None, Some(size)) => format!("{low} + {}", number(size - 1.0)),
                _ => unreachable!(),
            };
            if let Some((base, width)) = step.even {
                let base = base.map_or_else(|| format!("{}({low})", step.part), number);
                let more = self.fresh("more");
                self.say(&format!("let {more} = {told} - {base}"));
                self.open(&format!(
                    "if {more} < 0 || {low} + {more} * {} > {top} {{",
                    number(width)
                ));
                self.say("s.bad = true");
                self.say(&format!("{more} = 0"));
                self.close();
                self.say(&format!("{low} = {low} + {more} * {}", number(width)));
                if step.size.is_none() {
                    let next = self.fresh("high");
                    self.say(&format!(
                        "let {next} = ({top}).min({low} + {})",
                        number(width - 1.0)
                    ));
                    high = Some(next);
                } else {
                    high = None;
                }
            } else {
                let start = self.fresh("start");
                let next = self.fresh("high");
                self.say(&format!(
                    "let {start} = back_from({}, {low}, {top}, {told})",
                    step.part
                ));
                self.say(&format!(
                    "let {next} = back_from({}, {low}, {top}, {told} + 1) - 1",
                    step.part
                ));
                self.open(&format!("if {start} > {next} {{"));
                self.say("s.bad = true");
                self.say(&format!("{start} = {low}"));
                self.say(&format!("{next} = {low}"));
                self.close();
                self.say(&format!("{low} = {start}"));
                high = Some(next);
            }
            size = step.size;
        }
        for (part, key) in &plan.checks {
            let told = scope.bound[key].clone();
            self.open(&format!("if {part}({low}) != {told} {{"));
            self.say("s.bad = true");
            self.close();
        }
        if let [only] = group.as_slice() {
            scope.bound.insert(*only, low);
        } else {
            for (at, &one) in group.iter().enumerate() {
                let name = self.fresh("b");
                self.say(&format!("let {name} = {}", unpacked(&low, at, group.len())));
                scope.bound.insert(one, name);
            }
        }
        self.grammar.terms.show(id, &scope.bound).ok_or(lost)
    }

    fn part(&mut self, key: Id, group: &[Id]) -> Made<String> {
        let name = format!("back_part_{}", self.parts.len());
        let mut source = format!("fn {name}(n: number) -> number {{\n");
        let mut known = HashMap::new();
        for (at, &one) in group.iter().enumerate() {
            if group.len() == 1 {
                known.insert(one, "n".to_string());
            } else {
                let unpacked = unpacked("n", at, group.len());
                source.push_str(&format!("    let x{at} = {unpacked}\n"));
                known.insert(one, format!("x{at}"));
            }
        }
        let terms = &self.grammar.terms;
        let mut uses: BTreeMap<Id, usize> = BTreeMap::new();
        let mut stack = vec![key];
        while let Some(id) = stack.pop() {
            if known.contains_key(&id) || terms.is_const(id) {
                continue;
            }
            let count = uses.entry(id).or_default();
            *count += 1;
            if *count == 1 {
                stack.extend(terms.children(id));
            }
        }
        for (&id, &count) in &uses {
            if count > 1 {
                let shown = terms
                    .show(id, &known)
                    .ok_or("a number that depends on others")?;
                source.push_str(&format!("    let y{id} = {shown}\n"));
                known.insert(id, format!("y{id}"));
            }
        }
        let shown = terms
            .show(key, &known)
            .ok_or("a number that depends on others")?;
        source.push_str(&format!("    return {shown}\n}}\n"));
        let program = Parser::parse(&source).map_err(|error| error.message)?;
        self.grammar
            .terms
            .interpreter
            .run(&program)
            .map_err(|error| error.message)?;
        self.parts.push(source);
        Ok(name)
    }

    fn values(&mut self, part: &str, points: &[f64]) -> Made<Vec<f64>> {
        let points: Vec<String> = points.iter().map(|&n| number(n)).collect();
        let source = format!("[{}].map({part})", points.join(", "));
        let failed = || format!("the arithmetic of {part} stops with an error");
        match self.grammar.terms.run(&source).ok_or_else(failed)? {
            Value::List(items) => items
                .borrow()
                .iter()
                .map(|item| match item {
                    Value::Number(n) => Ok(n),
                    _ => Err(failed()),
                })
                .collect(),
            _ => Err(failed()),
        }
    }

    fn first(&mut self, part: &str, low: f64, high: f64, want: f64) -> Made<f64> {
        let (mut a, mut b) = (low, high + 1.0);
        while a < b {
            let step = ((b - a) / 32.0).ceil().max(1.0);
            let points: Vec<f64> = (0..32)
                .map(|k| a + step * f64::from(k))
                .take_while(|&n| n < b)
                .collect();
            let values = self.values(part, &points)?;
            match values.iter().position(|&value| value >= want) {
                Some(0) => return Ok(a),
                Some(at) => {
                    a = points[at - 1] + 1.0;
                    b = points[at];
                }
                None => a = points[points.len() - 1] + 1.0,
            }
        }
        Ok(a)
    }

    fn rises(&mut self, part: &str, low: f64, high: f64) -> Made<bool> {
        let size = high - low + 1.0;
        let mut points = vec![low, high];
        for at in 0..POINTS {
            let reach = if at % 2 == 0 {
                size
            } else {
                2f64.powf(self.below(size.log2().ceil() + 1.0)).min(size)
            };
            let offset = self.below(reach);
            points.push(if at % 4 == 1 {
                high - offset
            } else {
                low + offset
            });
        }
        points.sort_by(f64::total_cmp);
        Ok(self.values(part, &points)?.is_sorted())
    }

    fn plan(&mut self, group: &[Id], keys: &[Id]) -> Made<Plan> {
        let octets = group.iter().all(|&one| self.is_octet(one));
        let (low, high) = match group {
            _ if octets && group.len() <= 6 => (0.0, 256f64.powi(group.len() as i32) - 1.0),
            [_] => self.limits,
            _ => return Err("several numbers of any size are mixed in one part".to_string()),
        };
        let mut left = Vec::new();
        for &key in keys {
            left.push((self.part(key, group)?, key));
        }
        let mut intervals = Vec::new();
        for at in 0..SAMPLES {
            let size = high - low + 1.0;
            let reach = if at % 3 == 0 {
                size
            } else {
                2f64.powf(self.below(size.log2())) * 2.0
            };
            let truth = low + self.below(reach.min(size));
            intervals.push((truth, low, high));
        }
        let mut size = Some(high - low + 1.0);
        let mut plan = Plan {
            low,
            high,
            steps: Vec::new(),
            checks: Vec::new(),
        };
        while intervals.iter().any(|(_, low, high)| low < high) {
            let mut chosen = None;
            'parts: for (at, (part, _)) in left.iter().enumerate() {
                let mut next = Vec::new();
                for &(truth, low, high) in &intervals {
                    if low < high && !self.rises(part, low, high)? {
                        continue 'parts;
                    }
                    let value = self.values(part, &[truth])?[0];
                    let start = self.first(part, low, high, value)?;
                    let end = self.first(part, start, high, value + 0.5)? - 1.0;
                    if !(start <= truth && truth <= end) {
                        continue 'parts;
                    }
                    next.push((truth, start, end));
                }
                if next != intervals {
                    chosen = Some((at, next));
                    break;
                }
            }
            let Some((at, next)) = chosen else {
                return Err(self.unclear(&left, &intervals, group)?);
            };
            let (part, key) = left.remove(at);
            let even = if self.bisect {
                None
            } else {
                self.even(&part, &intervals, &next)?
            };
            let divides =
                even.and_then(|(_, width)| size.filter(|size| size % width == 0.0).map(|_| width));
            size = divides;
            plan.steps.push(Step {
                part,
                told: key,
                even,
                size,
            });
            intervals = next;
        }
        plan.checks = left;
        Ok(plan)
    }

    fn even(
        &mut self,
        part: &str,
        before: &[(f64, f64, f64)],
        after: &[(f64, f64, f64)],
    ) -> Made<Option<(Option<f64>, f64)>> {
        let mut width = None;
        let mut bases = Vec::new();
        for &(_, low, high) in before {
            let base = self.values(part, &[low])?[0];
            bases.push(base);
            let change = self.first(part, low, high, base + 0.5)? - low;
            if low + change <= high {
                if width.is_some_and(|width| width != change) {
                    return Ok(None);
                }
                width = Some(change);
            }
        }
        let Some(width) = width else { return Ok(None) };
        for ((&(truth, low, high), &(_, start, end)), base) in before.iter().zip(after).zip(&bases)
        {
            let value = self.values(part, &[truth])?[0];
            if start != low + (value - base) * width || end != high.min(start + width - 1.0) {
                return Ok(None);
            }
        }
        let same = bases.iter().all(|base| *base == bases[0]);
        Ok(Some((same.then_some(bases[0]), width)))
    }

    fn unclear(
        &mut self,
        left: &[(String, Id)],
        intervals: &[(f64, f64, f64)],
        group: &[Id],
    ) -> Made<String> {
        let named: Vec<String> = group
            .iter()
            .map(|&one| self.grammar.terms.named(one))
            .collect();
        let named = named.join(" and ");
        for &(truth, low, high) in intervals.iter().filter(|(_, low, high)| low < high) {
            let other = if truth < high {
                truth + 1.0
            } else {
                truth - 1.0
            };
            let mut same = low < high;
            for (part, _) in left {
                let values = self.values(part, &[truth, other])?;
                same &= values[0] == values[1];
            }
            if same {
                return Ok(format!(
                    "{named} is not told: {} and {} give the same text",
                    number(truth),
                    number(other)
                ));
            }
        }
        Ok(format!(
            "the text does not narrow {named} down to one value"
        ))
    }

    fn is_octet(&self, id: Id) -> bool {
        self.grammar.terms.octets.contains(&id)
            || matches!(self.grammar.terms.node(id), Node::Index(target, _)
                if *self.grammar.terms.ty(*target) == Type::Bytes)
    }
}

fn unpacked(from: &str, at: usize, count: usize) -> String {
    let weight = number(256f64.powi((count - 1 - at) as i32));
    if at == 0 {
        format!("({from} / {weight}).floor()")
    } else if at + 1 == count {
        format!("{from} % 256")
    } else {
        format!("({from} / {weight}).floor() % 256")
    }
}

fn told(starts: &BTreeSet<Start>) -> String {
    let each: Vec<String> = starts
        .iter()
        .map(|start| match start {
            Start::Lit(text) => format!("{text:?}"),
            Start::Digit => "digit".to_string(),
            Start::Any => "character".to_string(),
            Start::End => "end of the text".to_string(),
        })
        .collect();
    each.join(" or ")
}
