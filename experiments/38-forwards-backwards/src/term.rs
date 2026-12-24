use std::collections::{HashMap, HashSet};

use khipu::interpreter::{Interpreter, Value};
use khipu::parser::{EnumDecl, Expr, Op, Parser, Stmt, StructDecl, Type};
use khipu::value::{symbol, write_number};

pub type Id = usize;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Node {
    Var(String),
    Num(u64),
    Str(String),
    Bool(bool),
    None,
    List(Vec<Id>),
    Field(Id, String),
    Index(Id, Id),
    Neg(Id),
    Not(Id),
    Bin(Id, &'static str, Id),
    Method(Id, String, Vec<Id>),
    Fn(String, Vec<Id>),
    Cond(Id, Id, Id),
    Front(Id),
}

pub struct Terms {
    nodes: Vec<(Node, Type)>,
    index: HashMap<Node, Id>,
    pub structs: HashMap<String, StructDecl>,
    pub enums: HashMap<String, EnumDecl>,
    pub functions: HashMap<String, Expr>,
    pub items: HashMap<Id, Id>,
    pub letters: HashSet<Id>,
    pub octets: HashSet<Id>,
    pub interpreter: Interpreter,
}

pub fn quoted(text: &str) -> String {
    let mut out = "\"".to_string();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '$' => out.push_str("\\$"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn number(n: f64) -> String {
    let mut out = String::new();
    let _ = write_number(&mut out, n);
    out
}

fn result_of(name: &str, target: &Type) -> Type {
    match name {
        "len" | "floor" | "ceil" | "round" | "abs" | "sqrt" | "pow" | "min" | "max" | "clamp"
        | "sum" | "count" => Type::Number,
        "to_string" | "upper" | "lower" | "trim" | "replace" | "repeat" | "join" => Type::Str,
        "contains" | "starts_with" | "ends_with" | "any" | "all" | "is_empty" => Type::Bool,
        "to_bytes" => Type::Bytes,
        "chars" | "split" | "lines" => Type::List(Box::new(Type::Str)),
        "slice" | "reversed" | "sorted" | "filter" | "concat" | "sort_by" => target.clone(),
        "first" | "last" | "pop" | "find" => match target {
            Type::List(inner) => Type::Optional(inner.clone()),
            _ => Type::Any,
        },
        "index_of" | "to_number" => Type::Optional(Box::new(Type::Number)),
        _ => Type::Any,
    }
}

impl Terms {
    pub fn new(source: &str) -> Result<Terms, String> {
        let program = Parser::parse(source).map_err(|error| error.message)?;
        let mut interpreter = Interpreter::new();
        interpreter.run(&program).map_err(|error| error.message)?;
        let mut terms = Terms {
            nodes: Vec::new(),
            index: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            functions: HashMap::new(),
            items: HashMap::new(),
            letters: HashSet::new(),
            octets: HashSet::new(),
            interpreter,
        };
        for (_, stmt) in &program {
            match stmt {
                Stmt::Struct(decl) => {
                    terms.structs.insert(decl.name.clone(), (**decl).clone());
                }
                Stmt::Enum(decl) => {
                    terms.enums.insert(decl.name.clone(), (**decl).clone());
                }
                Stmt::Let(name, _, function @ Expr::Function { .. }) => {
                    terms.functions.insert(name.clone(), function.clone());
                }
                _ => {}
            }
        }
        Ok(terms)
    }

    pub fn node(&self, id: Id) -> &Node {
        &self.nodes[id].0
    }

    pub fn ty(&self, id: Id) -> &Type {
        &self.nodes[id].1
    }

    pub fn kind(&self, id: Id) -> &Type {
        match self.ty(id) {
            Type::Optional(inner) => inner,
            ty => ty,
        }
    }

    fn add(&mut self, node: Node, ty: Type) -> Id {
        if let Some(&id) = self.index.get(&node) {
            return id;
        }
        self.nodes.push((node.clone(), ty));
        self.index.insert(node, self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    pub fn var(&mut self, name: &str, ty: Type) -> Id {
        self.add(Node::Var(name.to_string()), ty)
    }

    pub fn num(&mut self, n: f64) -> Id {
        self.add(Node::Num((n + 0.0).to_bits()), Type::Number)
    }

    pub fn text(&mut self, text: &str) -> Id {
        self.add(Node::Str(text.to_string()), Type::Str)
    }

    pub fn as_number(&self, id: Id) -> Option<f64> {
        match self.node(id) {
            Node::Num(bits) => Some(f64::from_bits(*bits)),
            _ => None,
        }
    }

    pub fn is_const(&self, id: Id) -> bool {
        match self.node(id) {
            Node::Num(_) | Node::Str(_) | Node::Bool(_) | Node::None => true,
            Node::List(items) => items.iter().all(|&item| self.is_const(item)),
            _ => false,
        }
    }

    pub fn children(&self, id: Id) -> Vec<Id> {
        match self.node(id) {
            Node::Var(_) | Node::Num(_) | Node::Str(_) | Node::Bool(_) | Node::None => Vec::new(),
            Node::List(items) | Node::Fn(_, items) => items.clone(),
            Node::Field(a, _) | Node::Neg(a) | Node::Not(a) | Node::Front(a) => vec![*a],
            Node::Index(a, b) | Node::Bin(a, _, b) => vec![*a, *b],
            Node::Method(a, _, args) => std::iter::once(*a).chain(args.iter().copied()).collect(),
            Node::Cond(a, b, c) => vec![*a, *b, *c],
        }
    }

    fn type_of(&self, node: &Node) -> Type {
        let field = |id: Id, name: &str| match self.ty(id) {
            Type::Named(owner) => self
                .structs
                .get(owner)
                .and_then(|decl| decl.fields.iter().find(|(field, _)| field == name))
                .map_or(Type::Any, |(_, ty)| ty.clone()),
            _ => Type::Any,
        };
        match node {
            Node::Var(_) => Type::Any,
            Node::Num(_) | Node::Neg(_) => Type::Number,
            Node::Str(_) => Type::Str,
            Node::Bool(_) | Node::Not(_) => Type::Bool,
            Node::None => Type::None,
            Node::List(items) => Type::List(Box::new(
                items
                    .first()
                    .map_or(Type::Any, |&item| self.ty(item).clone()),
            )),
            Node::Field(target, name) => field(*target, name),
            Node::Index(target, _) => match self.ty(*target) {
                Type::List(inner) => (**inner).clone(),
                Type::Str => Type::Str,
                Type::Bytes => Type::Number,
                _ => Type::Any,
            },
            Node::Bin(a, op, b) => match *op {
                "+" | "-" | "*" | "/" | "%" => Type::Number,
                "??" => match self.ty(*a) {
                    Type::Optional(inner) => (**inner).clone(),
                    Type::None => self.ty(*b).clone(),
                    ty => ty.clone(),
                },
                _ => Type::Bool,
            },
            Node::Method(target, name, _) => result_of(name, self.ty(*target)),
            Node::Fn(name, _) => match self.functions.get(name) {
                Some(Expr::Function {
                    returns: Some(ty), ..
                }) => ty.clone(),
                _ if name == "range" => Type::List(Box::new(Type::Number)),
                _ if name == "bytes" => Type::Bytes,
                _ => Type::Any,
            },
            Node::Cond(_, a, _) => self.ty(*a).clone(),
            Node::Front(target) => self.ty(*target).clone(),
        }
    }

    pub fn make(&mut self, node: Node) -> Id {
        let node = match node {
            Node::Method(target, name, args) if name == "is_empty" && args.is_empty() => {
                let len = self.make(Node::Method(target, "len".to_string(), Vec::new()));
                let zero = self.num(0.0);
                Node::Bin(len, "==", zero)
            }
            Node::Bin(a, op @ ("==" | "!="), b)
                if matches!(self.node(b), Node::Str(text) if text.is_empty())
                    || matches!(self.node(b), Node::List(items) if items.is_empty()) =>
            {
                let len = self.make(Node::Method(a, "len".to_string(), Vec::new()));
                let zero = self.num(0.0);
                Node::Bin(len, op, zero)
            }
            Node::Fn(name, args) if name == "len" && args.len() == 1 => {
                Node::Method(args[0], name, Vec::new())
            }
            Node::Fn(name, args)
                if name == "range" && args.len() == 2 && self.as_number(args[0]) == Some(0.0) =>
            {
                Node::Fn(name, vec![args[1]])
            }
            other => other,
        };
        if let Some(&id) = self.index.get(&node) {
            return self.items.get(&id).copied().unwrap_or(id);
        }
        let ty = self.type_of(&node);
        let leaf = matches!(
            node,
            Node::Var(_) | Node::Num(_) | Node::Str(_) | Node::Bool(_) | Node::None | Node::List(_)
        );
        let id = self.add(node, ty);
        if !leaf
            && self.children(id).iter().all(|&child| self.is_const(child))
            && let Some(source) = self.show(id, &HashMap::new())
            && let Some(value) = self.run(&source)
            && let Some(constant) = self.constant(&value)
        {
            self.items.insert(id, constant);
            return constant;
        }
        id
    }

    pub fn run(&mut self, source: &str) -> Option<Value> {
        let program = Parser::parse(source).ok()?;
        self.interpreter.run_with_budget(&program, 20).ok()?
    }

    pub fn constant(&mut self, value: &Value) -> Option<Id> {
        Some(match value {
            Value::Number(n) => self.num(*n),
            Value::Bool(b) => self.add(Node::Bool(*b), Type::Bool),
            Value::Str(text) => self.text(text),
            Value::None => self.add(Node::None, Type::None),
            Value::List(items) => {
                let items: Vec<Value> = items.borrow().iter().collect();
                let ids: Option<Vec<Id>> = items.iter().map(|item| self.constant(item)).collect();
                self.make(Node::List(ids?))
            }
            _ => return None,
        })
    }

    pub fn with(&mut self, id: Id, pins: &[(Id, f64)]) -> Id {
        if let Some((_, n)) = pins.iter().find(|(pinned, _)| *pinned == id) {
            return self.num(*n);
        }
        let node = self.node(id).clone();
        let mut again = |id: Id| self.with(id, pins);
        let node = match node {
            Node::List(items) => Node::List(items.into_iter().map(again).collect()),
            Node::Fn(name, args) => Node::Fn(name, args.into_iter().map(again).collect()),
            Node::Field(a, name) => Node::Field(again(a), name),
            Node::Index(a, b) => Node::Index(again(a), again(b)),
            Node::Neg(a) => Node::Neg(again(a)),
            Node::Not(a) => Node::Not(again(a)),
            Node::Bin(a, op, b) => Node::Bin(again(a), op, again(b)),
            Node::Method(a, name, args) => {
                Node::Method(again(a), name, args.into_iter().map(again).collect())
            }
            Node::Cond(a, b, c) => Node::Cond(again(a), again(b), again(c)),
            _ => return id,
        };
        self.make(node)
    }

    pub fn show(&self, id: Id, known: &HashMap<Id, String>) -> Option<String> {
        if let Some(name) = known.get(&id) {
            return Some(name.clone());
        }
        let list = |items: &[Id]| -> Option<String> {
            let items: Option<Vec<String>> =
                items.iter().map(|&item| self.show(item, known)).collect();
            Some(items?.join(", "))
        };
        Some(match self.node(id) {
            Node::Var(_) | Node::Front(_) => return None,
            Node::Num(bits) => match f64::from_bits(*bits) {
                n if n < 0.0 => format!("({})", number(n)),
                n => number(n),
            },
            Node::Str(text) if text.contains(['\r', '\0']) => {
                let bytes: Vec<String> = text.bytes().map(|byte| byte.to_string()).collect();
                format!("(bytes([{}]).to_string() ?? \"\")", bytes.join(", "))
            }
            Node::Str(text) => quoted(text),
            Node::Bool(b) => b.to_string(),
            Node::None => "none".to_string(),
            Node::List(items) => format!("[{}]", list(items)?),
            Node::Field(a, name) => format!("{}.{name}", self.show(*a, known)?),
            Node::Index(a, b) => format!("{}[{}]", self.show(*a, known)?, self.show(*b, known)?),
            Node::Neg(a) => format!("(-{})", self.show(*a, known)?),
            Node::Not(a) => format!("!({})", self.show(*a, known)?),
            Node::Bin(a, op, b) => {
                format!("({} {op} {})", self.show(*a, known)?, self.show(*b, known)?)
            }
            Node::Method(a, name, args) => {
                let target = self.show(*a, known)?;
                let target = if matches!(self.node(*a), Node::Num(_)) {
                    format!("({target})")
                } else {
                    target
                };
                format!("{target}.{name}({})", list(args)?)
            }
            Node::Fn(name, args) => format!("{name}({})", list(args)?),
            Node::Cond(a, b, c) => format!(
                "match {} {{ true => {}, false => {} }}",
                self.show(*a, known)?,
                self.show(*b, known)?,
                self.show(*c, known)?
            ),
        })
    }

    pub fn named(&self, id: Id) -> String {
        let mut known = HashMap::new();
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            match self.node(id) {
                Node::Var(name) => {
                    let name = name.split('#').next().unwrap_or(name);
                    known.insert(id, name.to_string());
                }
                Node::Front(target) => {
                    known.insert(id, format!("the front of {}", self.named(*target)));
                }
                _ => stack.extend(self.children(id)),
            }
        }
        self.show(id, &known).unwrap_or_default()
    }
}

pub fn sign(op: Op) -> &'static str {
    symbol(op)
}
