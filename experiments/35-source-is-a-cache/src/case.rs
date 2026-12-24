use khipu::interpreter::{Interpreter, Value};
use khipu::parser::{Block, Expr, Parser, Stmt, Type};
use khipu::property::{Measured, Outcome, check_contracts, check_costs};
use khipu::value::equal;

use crate::{inputs, show};

const SLICES: usize = 1;
const RANDOM: usize = 10_000;

pub fn pieces(text: &str) -> Vec<(String, Vec<String>)> {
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
            let (_, tests) = found.last_mut().unwrap();
            tests.push(piece.trim_end().to_string());
        }
    }
    found
}

pub fn body_of(source: &str) -> String {
    let program = Parser::parse(source).unwrap_or_else(|e| panic!("{}\n{source}", e.message));
    match function(&program) {
        Expr::Function { body, .. } => show::block(body, 0),
        _ => unreachable!(),
    }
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

pub struct Case {
    pub name: String,
    pub head: String,
    pub written: Vec<String>,
    pub params: Vec<(String, Type)>,
    pub returns: Type,
    tests: Vec<Block>,
    promises: bool,
    costs: bool,
}

impl Case {
    pub fn new(name: &str, written: &[String], clauses_only: bool) -> Case {
        let used = if clauses_only { 1 } else { written.len() };
        let head = written[0].clone();
        let source = format!(
            "{head}\n{{\n    return none\n}}\n{}",
            written[1..used].join("\n")
        );
        let program = Parser::parse(&source).unwrap_or_else(|e| panic!("{}\n{source}", e.message));
        let Expr::Function {
            params,
            param_types,
            returns,
            ..
        } = function(&program)
        else {
            unreachable!()
        };
        let starts = |words: &[&str]| {
            head.lines()
                .any(|line| words.iter().any(|word| line.trim().starts_with(word)))
        };
        Case {
            name: name.to_string(),
            params: params
                .iter()
                .cloned()
                .zip(param_types.iter().map(|ty| ty.clone().unwrap()))
                .collect(),
            returns: returns.clone().unwrap(),
            promises: starts(&["ensures ", "requires "]),
            costs: starts(&["costs "]),
            written: written[..used].to_vec(),
            tests: program
                .iter()
                .filter_map(|(line, stmt)| match stmt {
                    Stmt::Test(_, body) => Some(called(*line, body)),
                    _ => None,
                })
                .collect(),
            head,
        }
    }

    pub fn clauses(&self, word: &str) -> Vec<String> {
        self.head
            .lines()
            .filter_map(|line| line.trim().strip_prefix(word))
            .map(|text| text.trim().to_string())
            .collect()
    }

    pub fn types(&self) -> Vec<Type> {
        self.params.iter().map(|(_, ty)| ty.clone()).collect()
    }

    pub fn define(&self, body: &str, interpreter: &mut Interpreter) -> Option<Block> {
        let program = Parser::parse(&format!("{}\n{body}\n", self.head)).ok()?;
        let setup: Block = program
            .iter()
            .filter(|(_, stmt)| !matches!(stmt, Stmt::Test(..)))
            .cloned()
            .collect();
        interpreter.run(&setup).ok()?;
        Some(program)
    }

    pub fn passes(&self, body: &str, interpreter: &mut Interpreter) -> bool {
        let Some(program) = self.define(body, interpreter) else {
            return false;
        };
        self.tests
            .iter()
            .all(|test| interpreter.run_with_budget(test, SLICES).is_ok())
            && self.keeps_promises(&program, interpreter)
    }

    fn keeps_promises(&self, program: &Block, interpreter: &mut Interpreter) -> bool {
        let kept = !self.promises
            || check_contracts(program, interpreter)
                .iter()
                .all(|(_, outcome)| !matches!(outcome, Outcome::Broke { .. }));
        kept && (!self.costs
            || check_costs(program, interpreter)
                .iter()
                .all(|cost| !matches!(cost.measured, Measured::Broke(_))))
    }

    pub fn call(&self, args: &[Expr]) -> Block {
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

    pub fn shown(&self, args: &[Expr]) -> String {
        let args: Vec<String> = args.iter().map(|arg| show::expr(arg, 0)).collect();
        format!("{}({})", self.name, args.join(", "))
    }
}

fn called(line: usize, body: &Block) -> Block {
    let function = Expr::Function {
        name: String::new(),
        type_params: Vec::new(),
        params: Vec::new(),
        param_types: Vec::new(),
        returns: None,
        uses: None,
        costs: None,
        body: std::sync::Arc::new(body.clone()),
    };
    let call = Expr::Call(Box::new(function), Vec::new());
    vec![(line, Stmt::Expr(call))]
}

pub type Answer = Result<Value, String>;

pub fn answer(call: &Block, interpreter: &mut Interpreter) -> Answer {
    match interpreter.run_with_budget(call, SLICES) {
        Ok(value) => Ok(value.unwrap()),
        Err(error) => {
            assert!(error.stage.is_none(), "{}", error.message);
            Err(error.message)
        }
    }
}

pub fn agree(a: &Answer, b: &Answer) -> bool {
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

pub struct Known {
    pub args: Vec<Expr>,
    pub call: Block,
    pub answer: Answer,
}

pub struct Judge {
    pub known: Vec<Known>,
    pub edges: usize,
}

impl Judge {
    pub fn new(case: &Case, original: &str) -> Judge {
        let mut interpreter = Interpreter::new();
        case.define(original, &mut interpreter).unwrap();
        let types = case.types();
        let mut judge = Judge {
            known: Vec::new(),
            edges: 0,
        };
        for args in inputs::edges(&types) {
            judge.add(case, args, &mut interpreter);
        }
        judge.edges = judge.known.len();
        let mut rng = inputs::Rng::new(&case.name, 2);
        while judge.known.len() - judge.edges < RANDOM {
            judge.add(case, inputs::random(&mut rng, &types), &mut interpreter);
        }
        judge
    }

    fn add(&mut self, case: &Case, args: Vec<Expr>, interpreter: &mut Interpreter) {
        let call = case.call(&args);
        let answer = answer(&call, interpreter);
        let refused = format!("{} requires ", case.name);
        if !matches!(&answer, Err(message) if message.starts_with(&refused)) {
            self.known.push(Known { args, call, answer });
        }
    }

    pub fn random(&self) -> &[Known] {
        &self.known[self.edges..]
    }

    pub fn different_answers(&self) -> bool {
        let first = &self.known[0].answer;
        self.known.iter().any(|known| !agree(&known.answer, first))
    }

    pub fn told(&self, case: &Case, body: &str) -> Option<String> {
        told(case, body, &self.known, &mut Interpreter::new()).map(|(_, text)| text)
    }
}

pub fn told<'a>(
    case: &Case,
    body: &str,
    known: &'a [Known],
    interpreter: &mut Interpreter,
) -> Option<(&'a Known, String)> {
    case.define(body, interpreter).unwrap();
    let show = |answer: &Answer| match answer {
        Ok(value) => format!("{value:?}"),
        Err(message) => format!("error: {message}"),
    };
    known.iter().find_map(|known| {
        let given = answer(&known.call, interpreter);
        (!agree(&given, &known.answer)).then(|| {
            let (right, wrong) = (show(&known.answer), show(&given));
            let call = case.shown(&known.args);
            (known, format!("{call} should give {right}, gives {wrong}"))
        })
    })
}
