mod edits;
mod inputs;
mod show;

use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use edits::{KINDS, Library};
use khipu::interpreter::{Interpreter, Value};
use khipu::lexer::{Token, lex};
use khipu::parser::{Block, Expr, Parser, Stmt, Type};
use khipu::property::{Measured, Outcome, check_contracts, check_costs};
use khipu::value::equal;
use serde_json::{Value as Json, json};

const SLICES: usize = 1;
const SEARCH: Duration = Duration::from_secs(9);
const ALIKE: usize = 60;
const SHOWN: usize = 10;
const RANDOM: usize = 10_000;
const ANSWERS: usize = 10;

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn pieces(text: &str) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    let mut whole: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with("fn ") || line.starts_with("test ") {
            whole.push(String::new());
        }
        let piece = whole.last_mut().expect("a file starts with a function");
        piece.push_str(line);
        piece.push('\n');
    }
    for piece in whole {
        if let Some(rest) = piece.strip_prefix("fn ") {
            let name = rest.split(['(', '<']).next().unwrap().to_string();
            found.push((name, vec![piece.trim_end().to_string()]));
        } else {
            let (name, tests) = found.last_mut().unwrap();
            assert!(piece.starts_with(&format!("test \"{name}, ")), "{piece}");
            tests.push(piece.trim_end().to_string());
        }
    }
    found
}

struct Case {
    name: String,
    head: String,
    tests: Vec<(String, Block)>,
    params: Vec<(String, Type)>,
    slow: bool,
    promises: bool,
}

fn function(program: &Block) -> &Expr {
    program
        .iter()
        .find_map(|(_, stmt)| match stmt {
            Stmt::Let(_, _, function @ Expr::Function { .. }) => Some(function),
            _ => None,
        })
        .unwrap()
}

fn body_of(source: &str) -> Block {
    let program = Parser::parse(source).unwrap_or_else(|e| panic!("{}\n{source}", e.message));
    match function(&program) {
        Expr::Function { body, .. } => (**body).clone(),
        _ => unreachable!(),
    }
}

fn tests_in(source: &str) -> Vec<(String, Block)> {
    let program = Parser::parse(source).unwrap_or_else(|e| panic!("{}\n{source}", e.message));
    program
        .into_iter()
        .filter_map(|(line, stmt)| match stmt {
            Stmt::Test(title, body) => {
                let function = Expr::Function {
                    name: String::new(),
                    type_params: Vec::new(),
                    params: Vec::new(),
                    param_types: Vec::new(),
                    returns: None,
                    uses: None,
                    costs: None,
                    body: std::sync::Arc::new(body),
                };
                let call = Expr::Call(Box::new(function), Vec::new());
                Some((title, vec![(line, Stmt::Expr(call))]))
            }
            _ => None,
        })
        .collect()
}

impl Case {
    fn new(name: &str, written: &[String], broken: &str, clauses_only: bool) -> Case {
        let head = written[0].clone();
        let signature = head.lines().next().unwrap();
        assert!(
            broken.starts_with(&format!("{signature} {{")),
            "{name}: another signature"
        );
        let used = if clauses_only { 1 } else { written.len() };
        let program = Parser::parse(broken).unwrap();
        let Expr::Function {
            params,
            param_types,
            ..
        } = function(&program)
        else {
            unreachable!()
        };
        Case {
            name: name.to_string(),
            tests: tests_in(&written[..used].join("\n\n")),
            params: params
                .iter()
                .cloned()
                .zip(param_types.iter().map(|ty| ty.clone().unwrap()))
                .collect(),
            slow: head.lines().any(|line| line.trim().starts_with("costs ")),
            promises: head.lines().any(|line| {
                line.trim().starts_with("ensures ") || line.trim().starts_with("requires ")
            }),
            head,
        }
    }

    fn types(&self) -> Vec<Type> {
        self.params.iter().map(|(_, ty)| ty.clone()).collect()
    }

    fn source(&self, body: &str) -> String {
        format!("{}\n{body}\n", self.head)
    }

    fn define(&self, body: &str, interpreter: &mut Interpreter) -> Option<Block> {
        let program = Parser::parse(&self.source(body)).ok()?;
        let setup: Block = program
            .iter()
            .filter(|(_, stmt)| !matches!(stmt, Stmt::Test(..)))
            .cloned()
            .collect();
        interpreter.run(&setup).ok()?;
        Some(program)
    }

    fn failing(&self, body: &str, interpreter: &mut Interpreter) -> Vec<String> {
        let program = self.define(body, interpreter).expect("the source loads");
        let mut found: Vec<String> = self
            .tests
            .iter()
            .filter_map(|(title, test)| {
                let error = interpreter.run_with_budget(test, SLICES).err()?;
                Some(format!("{title}: {}", error.message))
            })
            .collect();
        found.extend(self.broken_promises(&program, interpreter));
        found
    }

    fn broken_promises(&self, program: &Block, interpreter: &mut Interpreter) -> Vec<String> {
        let mut found = Vec::new();
        if self.promises {
            for (_, outcome) in check_contracts(program, interpreter) {
                if let Outcome::Broke { call, error } = outcome {
                    found.push(format!("{call}: {}", error.message));
                }
            }
        }
        if self.slow {
            for cost in check_costs(program, interpreter) {
                if let Measured::Broke(error) = cost.measured {
                    found.push(error.message);
                }
            }
        }
        found
    }

    fn passes(&self, body: &str, interpreter: &mut Interpreter) -> bool {
        self.define(body, interpreter).is_some()
            && self
                .tests
                .iter()
                .all(|(_, test)| interpreter.run_with_budget(test, SLICES).is_ok())
    }

    fn keeps_promises(&self, body: &str, interpreter: &mut Interpreter) -> bool {
        if !self.promises && !self.slow {
            return true;
        }
        let program = self.define(body, interpreter).unwrap();
        self.broken_promises(&program, interpreter).is_empty()
    }

    fn call(&self, args: &[Expr]) -> Block {
        let names: Vec<String> = (0..args.len()).map(|at| format!("a{at}")).collect();
        let mut program: Block = names
            .iter()
            .zip(args)
            .map(|(name, value)| (1, Stmt::Let(name.clone(), None, value.clone())))
            .collect();
        let variables: Vec<Expr> = names.iter().cloned().map(Expr::Variable).collect();
        let callee = Box::new(Expr::Variable(self.name.clone()));
        let mut fields = vec![("r".to_string(), Expr::Call(callee, variables.clone()))];
        for ((name, value), (_, ty)) in names.into_iter().zip(variables).zip(&self.params) {
            if matches!(ty, Type::List(_)) {
                fields.push((name, value));
            }
        }
        program.push((1, Stmt::Expr(Expr::Record(fields))));
        program
    }

    fn shown(&self, args: &[Expr]) -> String {
        let args: Vec<String> = args.iter().map(|arg| show::expr(arg, 0)).collect();
        format!("{}({})", self.name, args.join(", "))
    }
}

type Answer = Result<Value, String>;

fn answer(call: &Block, interpreter: &mut Interpreter) -> Answer {
    match interpreter.run_with_budget(call, SLICES) {
        Ok(value) => Ok(value.unwrap()),
        Err(error) => {
            assert!(error.stage.is_none(), "{}", error.message);
            Err(error.message)
        }
    }
}

fn agree(a: &Answer, b: &Answer) -> bool {
    match (a, b) {
        (Ok(a), Ok(b)) => {
            equal(a, b) == Some(true) || {
                let (a, b) = (format!("{a:?}"), format!("{b:?}"));
                a == b && a.contains("NaN")
            }
        }
        (Err(a), Err(b)) => {
            let slow = khipu::interpreter::OUT_OF_TIME;
            a != slow && b != slow
        }
        _ => false,
    }
}

fn tokens(body: &str) -> Vec<Token> {
    lex(body)
        .unwrap()
        .into_iter()
        .map(|(token, _)| token)
        .filter(|token| *token != Token::Newline)
        .collect()
}

fn distance(a: &[Token], b: &[Token]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = if x == y {
                corner
            } else {
                1 + row[j].min(row[j + 1])
            };
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

#[derive(Clone)]
struct Found {
    body: String,
    kinds: Vec<usize>,
    rank: (bool, usize, usize, Vec<usize>, usize),
}

struct Search<'a> {
    case: &'a Case,
    original: Vec<Token>,
    seen: HashSet<u64>,
    found: Vec<Found>,
    tried: usize,
    started: Instant,
}

impl Search<'_> {
    fn attempt(&mut self, kinds: &[usize], body: &Block, interpreter: &mut Interpreter) {
        let text = show::block(body, 0);
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        if !self.seen.insert(hasher.finish()) {
            return;
        }
        self.tried += 1;
        if !self.case.passes(&text, interpreter) {
            return;
        }
        let after = tokens(&text);
        let unused = self
            .case
            .params
            .iter()
            .any(|(name, _)| !after.contains(&Token::Ident(name.clone())));
        let rank = (
            unused,
            kinds.len(),
            distance(&self.original, &after),
            kinds.to_vec(),
            self.tried,
        );
        self.found.push(Found {
            body: text,
            kinds: kinds.to_vec(),
            rank,
        });
    }

    fn best(&mut self, most: usize, interpreter: &mut Interpreter) -> Vec<Found> {
        self.found.sort_by(|a, b| a.rank.cmp(&b.rank));
        let types = self.case.types();
        let mut rng = inputs::Rng::new(&self.case.name, 1);
        let calls: Vec<Block> = (0..ALIKE)
            .map(|_| self.case.call(&inputs::random(&mut rng, &types)))
            .collect();
        let mut chosen: Vec<(Found, Vec<Answer>)> = Vec::new();
        for found in &self.found {
            if chosen.len() == most || self.started.elapsed() > SEARCH + SEARCH / 18 {
                break;
            }
            self.case.define(&found.body, interpreter).unwrap();
            let answers: Vec<Answer> = calls.iter().map(|call| answer(call, interpreter)).collect();
            let known = chosen
                .iter()
                .any(|(_, known)| known.iter().zip(&answers).all(|(a, b)| agree(a, b)));
            if !known && self.case.keeps_promises(&found.body, interpreter) {
                chosen.push((found.clone(), answers));
            }
        }
        chosen.into_iter().map(|(found, _)| found).collect()
    }
}

fn named(kinds: &[usize]) -> String {
    let names: Vec<&str> = kinds.iter().map(|kind| KINDS[*kind]).collect();
    names.join(" + ")
}

fn search(case: &Case, broken: &str, library: &Library) -> Json {
    let started = Instant::now();
    let mut interpreter = Interpreter::new();
    let body = body_of(broken);
    let text = show::block(&body, 0);
    let failing = case.failing(&text, &mut interpreter);
    let mut search = Search {
        case,
        original: tokens(&text),
        seen: HashSet::new(),
        found: Vec::new(),
        tried: 0,
        started,
    };
    let mut result = json!({ "name": case.name, "failing": failing });
    if failing.is_empty() {
        return result;
    }
    search.attempt(&[], &body, &mut interpreter);
    search.found.clear();
    let singles = edits::every(&body, &case.params, library);
    for (kind, body) in &singles {
        if started.elapsed() > SEARCH {
            break;
        }
        search.attempt(&[*kind], body, &mut interpreter);
    }
    result["singles"] = json!(search.tried - 1);
    result["pairs_left"] = json!(false);
    let early = search.best(1, &mut interpreter);
    if early.first().is_some_and(|found| !found.rank.0) {
        result["first_ms"] = json!(started.elapsed().as_millis());
    }
    'pairs: for (first, body) in &singles {
        for (second, body) in edits::every(body, &case.params, library) {
            if started.elapsed() > SEARCH {
                result["pairs_left"] = json!(true);
                break 'pairs;
            }
            search.attempt(&[*first, second], &body, &mut interpreter);
        }
    }
    let best = search.best(SHOWN, &mut interpreter);
    let total = started.elapsed().as_millis();
    if result.get("first_ms").is_none() && !best.is_empty() {
        result["first_ms"] = json!(total);
    }
    result["total_ms"] = json!(total);
    result["tried"] = json!(search.tried - 1);
    result["passed"] = json!(search.found.len());
    result["shown"] = best
        .iter()
        .map(|found| {
            json!({ "body": found.body, "edits": named(&found.kinds), "tokens": found.rank.2, "unused": found.rank.0 })
        })
        .collect();
    result["all"] = search.found.iter().map(|found| json!(found.body)).collect();
    result
}

struct Judge {
    original: String,
    calls: Vec<(Vec<Expr>, Block)>,
    answers: Vec<Answer>,
    random: usize,
}

impl Judge {
    fn new(case: &Case, original: &str) -> Judge {
        let mut interpreter = Interpreter::new();
        case.define(original, &mut interpreter).unwrap();
        let types = case.types();
        let mut judge = Judge {
            original: original.to_string(),
            calls: Vec::new(),
            answers: Vec::new(),
            random: 0,
        };
        for args in inputs::edges(&types) {
            judge.add(case, args, &mut interpreter);
        }
        let mut rng = inputs::Rng::new(&case.name, 2);
        while judge.random < RANDOM {
            if judge.add(case, inputs::random(&mut rng, &types), &mut interpreter) {
                judge.random += 1;
            }
        }
        judge
    }

    fn add(&mut self, case: &Case, args: Vec<Expr>, interpreter: &mut Interpreter) -> bool {
        let call = case.call(&args);
        let answer = answer(&call, interpreter);
        if matches!(&answer, Err(message) if message.starts_with(&format!("{} requires ", case.name)))
        {
            return false;
        }
        self.calls.push((args, call));
        self.answers.push(answer);
        true
    }

    fn wrong(&self, case: &Case, body: &str, interpreter: &mut Interpreter) -> Option<usize> {
        case.define(body, interpreter).unwrap();
        self.calls
            .iter()
            .zip(&self.answers)
            .position(|((_, call), known)| !agree(&answer(call, interpreter), known))
    }

    fn told(&self, case: &Case, at: usize, body: &str, interpreter: &mut Interpreter) -> String {
        case.define(body, interpreter).unwrap();
        let (args, call) = &self.calls[at];
        let show = |answer: &Answer| match answer {
            Ok(value) => format!("{value:?}"),
            Err(message) => format!("error: {message}"),
        };
        format!(
            "{} should give {}, gives {}",
            case.shown(args),
            show(&self.answers[at]),
            show(&answer(call, interpreter))
        )
    }
}

fn ask(case: &Case, judge: &Judge, all: &[String]) -> Json {
    let mut interpreter = Interpreter::new();
    let types = case.types();
    let mut rng = inputs::Rng::new(&case.name, 3);
    let calls: Vec<Vec<Expr>> = (0..500).map(|_| inputs::random(&mut rng, &types)).collect();
    let mut left: Vec<&String> = all.iter().collect();
    let mut asked = Vec::new();
    while let Some(first) = left.first().copied() {
        if !case.keeps_promises(first, &mut interpreter) {
            left.remove(0);
            continue;
        }
        if judge.wrong(case, first, &mut interpreter).is_none() {
            return json!({ "answers": asked.len(), "asked": asked, "right": first });
        }
        if asked.len() == ANSWERS {
            break;
        }
        case.define(first, &mut interpreter).unwrap();
        let mine: Vec<Answer> = calls
            .iter()
            .map(|args| answer(&case.call(args), &mut interpreter))
            .collect();
        let other = left[1..].iter().find_map(|body| {
            case.define(body, &mut interpreter).unwrap();
            calls
                .iter()
                .zip(&mine)
                .position(|(args, mine)| !agree(&answer(&case.call(args), &mut interpreter), mine))
        });
        let Some(at) = other else { break };
        let mut original = Interpreter::new();
        case.define(&judge.original, &mut original).unwrap();
        let known = answer(&case.call(&calls[at]), &mut original);
        asked.push(match &known {
            Ok(value) => format!("{} gives {value:?}", case.shown(&calls[at])),
            Err(message) => format!("{} stops: {message}", case.shown(&calls[at])),
        });
        left.retain(|body| {
            case.define(body, &mut interpreter).unwrap();
            agree(&answer(&case.call(&calls[at]), &mut interpreter), &known)
        });
    }
    json!({ "answers": null, "asked": asked })
}

fn judged(case: &Case, judge: &Judge, broken: &str, result: &mut Json) {
    let mut interpreter = Interpreter::new();
    let text = show::block(&body_of(broken), 0);
    let at = judge
        .wrong(case, &text, &mut interpreter)
        .unwrap_or_else(|| panic!("{}: no input tells the breakage", case.name));
    result["breakage"] = json!(judge.told(case, at, &text, &mut interpreter));
    result["edge_cases"] = json!(judge.calls.len() - judge.random);
    let random = &judge.answers[judge.answers.len() - judge.random..];
    result["random_values"] = json!(random.iter().filter(|answer| answer.is_ok()).count());
    let bodies = |list: &Json, field: Option<&str>| -> Vec<String> {
        let items = list.as_array().cloned().unwrap_or_default();
        items
            .iter()
            .map(|item| {
                field
                    .map_or(item, |field| &item[field])
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect()
    };
    let shown = bodies(&result["shown"], Some("body"));
    for (index, body) in shown.iter().enumerate() {
        match judge.wrong(case, body, &mut interpreter) {
            None => {
                if result.get("right_at").is_none() {
                    result["right_at"] = json!(index + 1);
                }
            }
            Some(at) => {
                result["shown"][index]["wrong"] =
                    json!(judge.told(case, at, body, &mut interpreter));
            }
        }
    }
    let all = bodies(&result["all"], None);
    let right = all.iter().position(|body| {
        judge.wrong(case, body, &mut interpreter).is_none()
            && case.keeps_promises(body, &mut interpreter)
    });
    if let Some(at) = right {
        result["right_among_passed"] = json!(at + 1);
        result["right"] = json!(all[at]);
        if result["right_at"] != 1 {
            result["asking"] = ask(case, judge, &all);
        }
    }
    result.as_object_mut().unwrap().remove("all");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["search", written, broken, rest @ ..] => {
            let broken: BTreeMap<String, Vec<String>> = pieces(&read(broken)).into_iter().collect();
            let library = Library::read();
            let only = rest.iter().find(|word| **word != "clauses");
            for (name, parts) in pieces(&read(written)) {
                if only.is_some_and(|only| *only != name) {
                    continue;
                }
                let broken = &broken[&name][0];
                let case = Case::new(&name, &parts, broken, rest.contains(&"clauses"));
                println!("{}", search(&case, broken, &library));
            }
        }
        ["judge", written, broken, originals, found] => {
            let broken: BTreeMap<String, Vec<String>> = pieces(&read(broken)).into_iter().collect();
            let originals: BTreeMap<String, Vec<String>> =
                pieces(&read(originals)).into_iter().collect();
            let written: BTreeMap<String, Vec<String>> =
                pieces(&read(written)).into_iter().collect();
            for line in read(found).lines() {
                let mut result: Json = serde_json::from_str(line).unwrap();
                let name = result["name"].as_str().unwrap().to_string();
                let case = Case::new(&name, &written[&name], &broken[&name][0], false);
                let original = show::block(&body_of(&originals[&name][0]), 0);
                let judge = Judge::new(&case, &original);
                judged(&case, &judge, &broken[&name][0], &mut result);
                println!("{result}");
            }
        }
        ["edits", broken] => {
            let library = Library::read();
            for (name, parts) in pieces(&read(broken)) {
                let body = body_of(&parts[0]);
                let again = show::block(&body, 0);
                let head = parts[0].lines().next().unwrap().split(" {").next().unwrap();
                assert_eq!(again, show::block(&body_of(&format!("{head} {again}")), 0));
                let case = Case::new(
                    &name,
                    &[format!("{head}\n    example true")],
                    &parts[0],
                    true,
                );
                let every = edits::every(&body, &case.params, &library);
                for (kind, body) in &every {
                    let text = show::block(body, 0);
                    let read = body_of(&format!("{head} {text}"));
                    assert_eq!(text, show::block(&read, 0), "{} in {name}", KINDS[*kind]);
                }
                println!("{name}: {} edits", every.len());
            }
        }
        _ => panic!(
            "usage: repair search written.kp broken.kp [clauses] [name] | repair judge written.kp broken.kp originals.kp found.jsonl | repair edits broken.kp"
        ),
    }
}
