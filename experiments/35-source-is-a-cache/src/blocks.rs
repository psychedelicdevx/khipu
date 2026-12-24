use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use khipu::checker::assignable;
use khipu::compiler::Globals;
use khipu::interpreter::Value;
use khipu::library::Library;
use khipu::parser::{Expr, Op, Parser, Stmt, Type};
use khipu::stdlib::PRELUDE;
use khipu::value::{List, binary};
use khipu::vm::Vm;

use crate::case::{Case, Known};

const LONGEST: f64 = 20_000.0;
const NOT_BLOCKS: [&str; 9] = [
    "list#pop",
    "list#remove",
    "Math.random",
    "Math.random_int",
    "Auth.hash",
    "Auth.token",
    "Auth.verify",
    "Session.key",
    "Metrics.render",
];
const GROUPS: [&str; 9] = [
    "string_", "number_", "list_", "bool_", "math_", "html_", "json_", "auth_", "bytes_",
];

#[derive(Clone)]
pub enum Kind {
    Method(String, Value),
    Function(Expr, Value),
    Operator(Op),
    And,
    Or,
    Coalesce,
    Not,
    Negate,
    Index,
    Items,
    Text(Value),
    Apply,
}

#[derive(Clone)]
pub struct Block {
    pub kind: Kind,
    params: Vec<Type>,
    vars: Vec<String>,
    result: Type,
    cost: u8,
}

impl Block {
    pub fn size(&self) -> u8 {
        match &self.kind {
            Kind::Function(Expr::Field(..), _) => 2,
            _ => 1,
        }
    }
}

#[derive(Clone)]
pub struct Signature {
    pub block: u16,
    pub args: Vec<u8>,
    pub result: u8,
}

pub enum Expected {
    Test(Value),
    Value(Value),
    Promise,
}

pub struct Point {
    pub args: Vec<Value>,
    pub expected: Expected,
}

pub struct World {
    vm: RefCell<Vm>,
    pub blocks: Vec<Block>,
    pub signatures: Vec<Signature>,
    pub inner: Vec<Signature>,
    pub types: Vec<Type>,
    pub points: Vec<Point>,
    pub loops: bool,
    give: Value,
    ensures: Option<Value>,
}

pub fn short(name: &str) -> &str {
    if name == "bytes_from" {
        return "bytes";
    }
    GROUPS
        .iter()
        .find_map(|group| name.strip_prefix(group))
        .unwrap_or(name)
}

fn level(costs: Option<&str>) -> u8 {
    match costs {
        Some(text) if text.contains("log") => 2,
        Some(text) if text.contains('*') => 3,
        Some(text) if text.contains("len") => 1,
        Some(_) => 0,
        None => 3,
    }
}

struct Listed {
    name: String,
    vars: Vec<String>,
    params: Vec<Type>,
    result: Type,
    cost: u8,
}

fn listed() -> Vec<Listed> {
    let lines: Vec<&str> = PRELUDE.lines().collect();
    let mut found = Vec::new();
    let mut owner = String::new();
    for (at, line) in lines.iter().enumerate() {
        if let Some(rest) = line.strip_prefix("struct ") {
            owner = format!("{}.", rest.trim_end_matches(" {"));
        } else if *line == "}" {
            owner.clear();
        }
        let Some(rest) = line.trim_start().strip_prefix("fn ") else {
            continue;
        };
        let head = rest.trim_end_matches(" {");
        if head.contains(" uses ")
            || !head.contains(") -> ")
            || head.contains("(self") && !head.contains("(self:")
        {
            continue;
        }
        let end = head.find(['(', '<']).unwrap();
        let name = format!("{owner}{}", &head[..end]);
        let source = format!("fn f{} {{ return none }}", &head[end..]);
        let program = Parser::parse(&source).unwrap();
        let (
            _,
            Stmt::Let(
                _,
                _,
                Expr::Function {
                    type_params,
                    param_types,
                    returns,
                    ..
                },
            ),
        ) = &program[0]
        else {
            unreachable!()
        };
        let costs = lines[at + 1..]
            .iter()
            .take_while(|line| !line.trim_start().starts_with(['{', '}']))
            .find_map(|line| line.trim_start().strip_prefix("costs "));
        found.push(Listed {
            name,
            vars: type_params.clone(),
            params: param_types.iter().map(|ty| ty.clone().unwrap()).collect(),
            result: returns.clone().unwrap(),
            cost: costs.map_or(0, |text| level(Some(text))),
        });
    }
    found
}

fn plain(ty: &Type, vars: &[String]) -> bool {
    match ty {
        Type::Number | Type::Bool | Type::Str | Type::Bytes => true,
        Type::List(inner) | Type::Optional(inner) => plain(inner, vars),
        Type::Named(name) | Type::Param(name) => vars.contains(name),
        Type::Function(params, result) => {
            params.iter().all(|ty| plain(ty, vars)) && plain(result, vars)
        }
        _ => false,
    }
}

fn list_of(ty: &Type) -> Type {
    Type::List(Box::new(ty.clone()))
}

fn optional(ty: &Type) -> Type {
    Type::Optional(Box::new(ty.clone()))
}

fn add(types: &mut Vec<Type>, ty: Type) {
    if !types.contains(&ty) {
        types.push(ty);
    }
}

fn spread(types: &mut Vec<Type>, ty: &Type) {
    add(types, ty.clone());
    match ty {
        Type::List(inner) => spread(types, inner),
        Type::Optional(inner) => spread(types, inner),
        Type::Function(params, result) => {
            for ty in params.iter().chain([&**result]) {
                spread(types, ty);
            }
        }
        Type::Any => {}
        simple => {
            add(types, list_of(simple));
            add(types, optional(simple));
        }
    }
}

fn unify(
    pattern: &Type,
    actual: &Type,
    vars: &[String],
    bound: &mut HashMap<String, Type>,
) -> bool {
    match (pattern, actual) {
        (Type::Named(name) | Type::Param(name), _) if vars.contains(name) => {
            if matches!(actual, Type::Function(..) | Type::None) {
                return false;
            }
            bound.entry(name.clone()).or_insert_with(|| actual.clone()) == actual
        }
        (Type::List(a), Type::List(b)) | (Type::Optional(a), Type::Optional(b)) => {
            unify(a, b, vars, bound)
        }
        (Type::Function(a, x), Type::Function(b, y)) => {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| unify(a, b, vars, bound))
                && unify(x, y, vars, bound)
        }
        _ => pattern == actual,
    }
}

fn filled(pattern: &Type, bound: &HashMap<String, Type>) -> Type {
    match pattern {
        Type::Named(name) | Type::Param(name) => {
            bound.get(name).cloned().unwrap_or_else(|| pattern.clone())
        }
        Type::List(inner) => list_of(&filled(inner, bound)),
        Type::Optional(inner) => optional(&filled(inner, bound)),
        other => other.clone(),
    }
}

fn concrete(at: u16, block: &Block, types: &[Type], out: &mut Vec<Signature>) {
    fn go(
        block: &Block,
        types: &[Type],
        chosen: &mut Vec<u8>,
        bound: &HashMap<String, Type>,
        see: &mut dyn FnMut(&[u8], &HashMap<String, Type>),
    ) {
        let Some(pattern) = block.params.get(chosen.len()) else {
            see(chosen, bound);
            return;
        };
        for (index, ty) in types.iter().enumerate() {
            let mut bound = bound.clone();
            if unify(pattern, ty, &block.vars, &mut bound) {
                chosen.push(index as u8);
                go(block, types, chosen, &bound, see);
                chosen.pop();
            }
        }
    }
    go(
        block,
        types,
        &mut Vec::new(),
        &HashMap::new(),
        &mut |args, bound| {
            let result = filled(&block.result, bound);
            if let Some(result) = types.iter().position(|ty| *ty == result) {
                out.push(Signature {
                    block: at,
                    args: args.to_vec(),
                    result: result as u8,
                });
            }
        },
    );
}

fn operators(types: &[Type], banned: &str) -> Vec<Block> {
    let t = || Type::Named("T".to_string());
    let mut blocks = Vec::new();
    let mut new = |kind: Kind, params: Vec<Type>, result: Type| {
        blocks.push(Block {
            kind,
            params,
            vars: vec!["T".to_string()],
            result,
            cost: 0,
        });
    };
    for op in [Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Rem] {
        new(
            Kind::Operator(op),
            vec![Type::Number, Type::Number],
            Type::Number,
        );
    }
    new(
        Kind::Operator(Op::Add),
        vec![Type::Str, Type::Str],
        Type::Str,
    );
    for op in [Op::Equal, Op::NotEqual] {
        new(Kind::Operator(op), vec![t(), t()], Type::Bool);
        new(Kind::Operator(op), vec![optional(&t()), t()], Type::Bool);
        new(
            Kind::Operator(op),
            vec![optional(&t()), Type::None],
            Type::Bool,
        );
    }
    for op in [Op::Less, Op::LessEqual] {
        new(
            Kind::Operator(op),
            vec![Type::Number, Type::Number],
            Type::Bool,
        );
    }
    new(Kind::And, vec![Type::Bool, Type::Bool], Type::Bool);
    new(Kind::Or, vec![Type::Bool, Type::Bool], Type::Bool);
    new(Kind::Not, vec![Type::Bool], Type::Bool);
    new(Kind::Negate, vec![Type::Number], Type::Number);
    new(Kind::Coalesce, vec![optional(&t()), t()], t());
    new(Kind::Index, vec![list_of(&t()), Type::Number], t());
    new(Kind::Index, vec![Type::Str, Type::Number], Type::Str);
    new(Kind::Items, vec![t()], list_of(&t()));
    new(Kind::Items, vec![t(), t()], list_of(&t()));
    for ty in types {
        if let Type::Function(params, result) = ty {
            let mut all = vec![ty.clone()];
            all.extend(params.iter().cloned());
            new(Kind::Apply, all, (**result).clone());
        }
        let shown = matches!(ty, Type::Number | Type::Bool | Type::Named(_));
        if shown && banned != "to_string" {
            new(Kind::Text(Value::None), vec![ty.clone()], Type::Str);
        }
    }
    blocks
}

fn points_in(case: &Case) -> Vec<(String, String)> {
    let call = format!("{}(", case.name);
    let mut found = Vec::new();
    for text in case.clauses("example ") {
        if text.matches(&call).count() == 1 {
            found.push((String::new(), format!("return ({text}) == true")));
        }
    }
    for test in &case.written[1..] {
        let mut lets = String::new();
        let mut names: Vec<&str> = Vec::new();
        let mut called: Vec<&str> = Vec::new();
        for line in test
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|line| *line != "}")
        {
            if let Some(rest) = line.strip_prefix("let ") {
                names.push(rest.split([':', ' ']).next().unwrap());
                lets += &format!("    {line}\n");
            } else if line.matches(&call).count() == 1 {
                let used: Vec<&str> = names
                    .iter()
                    .copied()
                    .filter(|name| {
                        line.contains(&format!("({name}")) || line.contains(&format!(", {name}"))
                    })
                    .collect();
                if !used.iter().any(|name| called.contains(name)) {
                    found.push((lets.clone(), format!("{line}\n    return true")));
                }
                called.extend(used);
            }
        }
    }
    found
}

fn long(value: &Value) -> f64 {
    match value {
        Value::Str(text) => text.len() as f64,
        Value::List(list) => list.borrow().len() as f64,
        _ => 1.0,
    }
}

fn giving(name: String, args: Vec<Expr>) -> (usize, Stmt) {
    let function = Expr::Function {
        name: name.clone(),
        type_params: Vec::new(),
        params: Vec::new(),
        param_types: Vec::new(),
        returns: None,
        uses: None,
        costs: None,
        body: std::sync::Arc::new(vec![(1, Stmt::Return(Some(Expr::List(args))))]),
    };
    (1, Stmt::Let(name, None, function))
}

impl World {
    pub fn new(case: &Case, answers: &[&Known], inputs: &[Vec<Expr>]) -> World {
        let banned = short(&case.name);
        let mut types = vec![Type::Number, Type::Bool, Type::Str, Type::None, Type::Bytes];
        add(&mut types, list_of(&Type::Number));
        add(&mut types, list_of(&Type::Str));
        add(&mut types, optional(&Type::Number));
        add(&mut types, optional(&Type::Str));
        for ty in case.types().iter().chain([&case.returns]) {
            spread(&mut types, ty);
        }

        let mut blocks = Vec::new();
        let mut source =
            String::from("let probed = []\nlet probing = [true]\nlet given = [none]\n");
        source += "fn give(value) { given = [value] }\n";
        source += "fn probed_all() { probing[0] = false }\n";
        source += "fn taken() {\n    let all = probed\n    probed = []\n    return all\n}\n";
        source += "fn text_of(value) { return \"${value}\" }\n";
        let names: Vec<String> = case.params.iter().map(|(name, _)| name.clone()).collect();
        let list = names.join(", ");
        source += &format!(
            "fn {}({list}) {{\n    if probing[0] {{\n        push(probed, [{list}])\n    }}\n    return given[0]\n}}\n",
            case.name
        );
        let library = Library::new();
        let numbers = ["sqrt", "pow", "abs", "floor", "ceil", "round", "min", "max"];
        for (at, item) in listed().into_iter().enumerate() {
            let (owner, own) = item
                .name
                .rsplit_once(['#', '.'])
                .unwrap_or(("", &item.name));
            let twin = owner == "Math" && numbers.contains(&own);
            if own == banned
                || twin
                || NOT_BLOCKS.contains(&item.name.as_str())
                || !item
                    .params
                    .iter()
                    .chain([&item.result])
                    .all(|ty| plain(ty, &item.vars))
            {
                continue;
            }
            let kind = if item.name.contains('#') {
                Kind::Method(own.to_string(), library.find(&item.name).unwrap())
            } else {
                library
                    .find(if owner.is_empty() { own } else { owner })
                    .unwrap();
                let args: Vec<String> = (0..item.params.len()).map(|at| format!("a{at}")).collect();
                let args = args.join(", ");
                source += &format!("fn block{at}({args}) {{ return {}({args}) }}\n", item.name);
                let callee = if owner.is_empty() {
                    Expr::Variable(own.to_string())
                } else {
                    Expr::Field(
                        Box::new(Expr::Variable(owner.to_string())),
                        own.to_string(),
                        0,
                    )
                };
                Kind::Function(callee, Value::Number(at as f64))
            };
            blocks.push(Block {
                kind,
                params: item.params,
                vars: item.vars,
                result: item.result,
                cost: item.cost,
            });
        }
        blocks.extend(operators(&types, banned));

        for name in ["Math", "Json", "Html", "bytes"] {
            library.find(name).unwrap();
        }
        let tests = points_in(case);
        for (at, (lets, check)) in tests.iter().enumerate() {
            source += &format!("fn check{at}() {{\n{lets}    {check}\n}}\n");
        }
        let all = |clauses: Vec<String>| -> String {
            let parts: Vec<String> = clauses.iter().map(|text| format!("({text})")).collect();
            if parts.is_empty() {
                "true".to_string()
            } else {
                parts.join(" && ")
            }
        };
        source += &format!(
            "fn allowed({list}) {{ return {} }}\n",
            all(case.clauses("requires "))
        );
        source += &format!(
            "fn promised({list}, result) {{ return {} }}\n",
            all(case.clauses("ensures "))
        );

        let mut program =
            Parser::parse(&source).unwrap_or_else(|e| panic!("{}\n{source}", e.message));
        let known = answers.iter().map(|known| known.args.clone()).enumerate();
        program.extend(known.map(|(at, args)| giving(format!("known{at}"), args)));
        let made = inputs.iter().cloned().enumerate();
        program.extend(made.map(|(at, args)| giving(format!("input{at}"), args)));
        let mut slots = Globals::default();
        slots.follow(&library.globals.borrow().names);
        library.define(&program, &mut slots);
        let get = |name: &str| library.find(name).unwrap();
        for block in &mut blocks {
            match &mut block.kind {
                Kind::Function(_, value) => {
                    let Value::Number(at) = value else {
                        unreachable!()
                    };
                    *value = get(&format!("block{at}"));
                }
                Kind::Text(value) => *value = get("text_of"),
                _ => {}
            }
        }

        let costs = level(case.clauses("costs ").first().map(String::as_str));
        let inside = if costs == 3 { 3 } else { 0 };
        let (mut signatures, mut inner) = (Vec::new(), Vec::new());
        for (at, block) in blocks.iter().enumerate() {
            if block.cost <= costs {
                concrete(at as u16, block, &types, &mut signatures);
            }
            if block.cost <= inside {
                concrete(at as u16, block, &types, &mut inner);
            }
        }
        let has_promise = !case.clauses("ensures ").is_empty();
        let mut world = World {
            give: get("give"),
            ensures: has_promise.then(|| get("promised")),
            vm: RefCell::new(Vm::over(Rc::clone(&library))),
            blocks,
            signatures,
            inner,
            types,
            points: Vec::new(),
            loops: costs > 0,
        };
        for at in 0..tests.len() {
            let check = get(&format!("check{at}"));
            world.call(&world.give, vec![Value::None]);
            world.call(&get("taken"), Vec::new());
            world.call(&check, Vec::new());
            let calls = items(&world.call(&get("taken"), Vec::new()).unwrap());
            world.points.push(Point {
                args: items(&calls[0]),
                expected: Expected::Test(check),
            });
        }
        world.call(&get("probed_all"), Vec::new());
        for (at, known) in answers.iter().enumerate() {
            let Ok(Value::Record(record)) = &known.answer else {
                continue;
            };
            let args = world.call(&get(&format!("known{at}")), Vec::new()).unwrap();
            world.points.push(Point {
                args: items(&args),
                expected: Expected::Value(record.borrow().get("r").unwrap()),
            });
        }
        for at in 0..if has_promise { inputs.len() } else { 0 } {
            let args = items(&world.call(&get(&format!("input{at}")), Vec::new()).unwrap());
            if matches!(
                world.call(&get("allowed"), args.clone()),
                Some(Value::Bool(true))
            ) {
                world.points.push(Point {
                    args,
                    expected: Expected::Promise,
                });
            }
        }
        world.points.truncate(64);
        world
    }

    pub fn fits(&self, ty: u8, wanted: &Type) -> bool {
        assignable(&self.types[ty as usize], wanted)
    }

    pub fn type_of(&self, ty: &Type) -> Option<u8> {
        self.types
            .iter()
            .position(|known| known == ty)
            .map(|at| at as u8)
    }

    pub fn call(&self, function: &Value, args: Vec<Value>) -> Option<Value> {
        self.vm.borrow_mut().call(function.clone(), args).ok()
    }

    pub fn accepts(&self, at: usize, result: &Value) -> bool {
        let point = &self.points[at];
        let holds = |value: Option<Value>| matches!(value, Some(Value::Bool(true)));
        let met = match &point.expected {
            Expected::Test(check) => {
                self.call(&self.give, vec![result.clone()]);
                holds(self.call(check, Vec::new()))
            }
            Expected::Value(value) => {
                let same = |a: &Value, b: &Value| khipu::value::equal(a, b) == Some(true);
                same(value, result)
                    || matches!((value, result), (Value::Number(a), Value::Number(b)) if a.is_nan() && b.is_nan())
            }
            Expected::Promise => true,
        };
        met && self.ensures.as_ref().is_none_or(|ensures| {
            let mut args = point.args.clone();
            args.push(result.clone());
            holds(self.call(ensures, args))
        })
    }

    pub fn apply(&self, block: u16, args: &[Option<Value>]) -> Option<Value> {
        let truth = |value: &Option<Value>| match value {
            Some(Value::Bool(b)) => Some(*b),
            _ => None,
        };
        let kind = &self.blocks[block as usize].kind;
        match kind {
            Kind::And => {
                return if truth(&args[0])? {
                    args[1].clone()
                } else {
                    args[0].clone()
                };
            }
            Kind::Or => {
                return if truth(&args[0])? {
                    args[0].clone()
                } else {
                    args[1].clone()
                };
            }
            Kind::Coalesce => {
                return match args[0].as_ref()? {
                    Value::None => args[1].clone(),
                    value => Some(value.clone()),
                };
            }
            _ => {}
        }
        let mut given = Vec::with_capacity(args.len());
        for arg in args {
            given.push(arg.clone()?);
        }
        match kind {
            Kind::Method(name, function) => {
                let last = match (name.as_str(), given.last()) {
                    ("repeat", Some(Value::Number(n))) => *n,
                    ("replace" | "join", Some(added)) => long(added),
                    _ => 0.0,
                };
                if last * long(&given[0]).max(1.0) > LONGEST {
                    return None;
                }
                self.call(function, given)
            }
            Kind::Function(_, function) | Kind::Text(function) => self.call(function, given),
            Kind::Apply => {
                let function = given.remove(0);
                self.call(&function, given)
            }
            Kind::Operator(op) => {
                let b = given.pop()?;
                binary(*op, given.pop()?, b).ok()
            }
            Kind::Not => truth(&args[0]).map(|b| Value::Bool(!b)),
            Kind::Negate => match given[0] {
                Value::Number(n) => Some(Value::Number(-n)),
                _ => None,
            },
            Kind::Index => {
                let Value::Number(n) = given[1] else {
                    return None;
                };
                if n < 0.0 || n.fract() != 0.0 {
                    return None;
                }
                match &given[0] {
                    Value::List(list) => list.borrow().get(n as usize),
                    Value::Str(text) => text
                        .chars()
                        .nth(n as usize)
                        .map(|c| Value::text(c.to_string())),
                    _ => None,
                }
            }
            Kind::Items => Some(Value::from_list(List::from_values(given))),
            Kind::And | Kind::Or | Kind::Coalesce => unreachable!(),
        }
    }

    pub fn written(&self, block: u16, mut args: Vec<Expr>) -> Expr {
        let boxed = |e: Expr| Box::new(e);
        let two = |mut args: Vec<Expr>, op: Op| {
            let b = args.pop().unwrap();
            Expr::Binary(boxed(args.pop().unwrap()), op, boxed(b))
        };
        match &self.blocks[block as usize].kind {
            Kind::Method(name, _) => {
                let target = args.remove(0);
                Expr::Call(boxed(Expr::Field(boxed(target), name.clone(), 0)), args)
            }
            Kind::Function(callee, _) => Expr::Call(boxed(callee.clone()), args),
            Kind::Apply => {
                let callee = args.remove(0);
                Expr::Call(boxed(callee), args)
            }
            Kind::Text(_) => Expr::Template(args),
            Kind::Operator(op) => two(args, *op),
            Kind::And => two(args, Op::And),
            Kind::Or => two(args, Op::Or),
            Kind::Coalesce => two(args, Op::Coalesce),
            Kind::Not => Expr::Not(boxed(args.remove(0))),
            Kind::Negate => Expr::Negate(boxed(args.remove(0))),
            Kind::Index => {
                let b = args.pop().unwrap();
                Expr::Index(boxed(args.pop().unwrap()), boxed(b))
            }
            Kind::Items => Expr::List(args),
        }
    }
}

pub fn items(value: &Value) -> Vec<Value> {
    match value {
        Value::List(list) => list.borrow().to_vec(),
        other => panic!("not a list: {other:?}"),
    }
}
