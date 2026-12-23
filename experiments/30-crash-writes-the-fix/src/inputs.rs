use khipu::parser::{Expr, Parser, Stmt, Type};

const NUMBERS: [f64; 26] = [
    0.0,
    1.0,
    -1.0,
    2.0,
    3.0,
    -3.0,
    4.0,
    5.0,
    10.0,
    0.5,
    -0.5,
    1.5,
    2.5,
    -2.5,
    0.1,
    0.75,
    -0.25,
    0.499_999_999_999_999_94,
    100.0,
    255.0,
    256.0,
    1000.0,
    1e-9,
    1e15,
    -1e15,
    4_503_599_627_370_497.0,
];
const STRINGS: [&str; 40] = [
    "",
    " ",
    "a",
    "ab",
    "b",
    "A",
    "abc",
    "  a ",
    "\ta\n",
    "ß",
    "İ",
    "é",
    "ça va",
    "a,b",
    "a,,b",
    ",",
    "\n",
    "a\n",
    "a\r\nb",
    "\n\na",
    "&<>\"'",
    "&amp;",
    "12.5",
    "-3",
    "1e3",
    " 7 ",
    "0x10",
    "abcabc",
    "aaa",
    "aa",
    "/",
    "/a/b",
    "/a/b/",
    "/:a/b",
    ":a",
    "{\"A\": true}",
    "null",
    "[1,2]",
    "\"Ab\"",
    "x.y",
];
const LISTS: [&[f64]; 14] = [
    &[],
    &[0.0],
    &[1.0],
    &[-1.0],
    &[1.0, 1.0],
    &[2.0, 1.0],
    &[1.0, 2.0],
    &[1.0, 2.0, 3.0],
    &[3.0, 1.0, 2.0],
    &[-1.0, -2.0],
    &[-3.0, -1.0, -2.0],
    &[1.0, 1.0, 2.0],
    &[0.1, 0.2, 0.3],
    &[256.0, -1.0, 0.5],
];
const TEXTS: [&[&str]; 9] = [
    &[],
    &[""],
    &["a"],
    &["a", "a"],
    &["b", "a"],
    &["b", "a", "b"],
    &["a", "", "A"],
    &["one", "three", "two"],
    &["tree", "a", "house", "tree"],
];
const LETTERS: [char; 24] = [
    'a', 'b', 'c', 'z', 'A', 'Z', '0', '7', ' ', ',', '-', 'é', '\n', 'ß', '/', ':', '&', '<', '>',
    '"', '\'', '.', '\r', 'a',
];
const FUNCTIONS: [&str; 12] = [
    "fn(v: number) -> bool { return v > 1 }",
    "fn(v: number) -> bool { return v < 0 }",
    "fn(v: number) -> bool { return v % 2 == 0 }",
    "fn(v: number) -> bool { return true }",
    "fn(v: number) -> bool { return false }",
    "fn(v: number) -> number { return v * 2 }",
    "fn(v: number) -> number { return -v }",
    "fn(v: number) -> number { return v.abs() }",
    "fn(v: number) -> number { return 1 }",
    "fn(t: number, v: number) -> number { return t + v }",
    "fn(t: number, v: number) -> number { return t * 2 - v }",
    "fn(t: number, v: number) -> number { return v }",
];

pub struct Rng(u64);

impl Rng {
    pub fn new(name: &str, salt: u64) -> Rng {
        let seed = name
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325 ^ salt, |hash: u64, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        Rng(seed.max(1))
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 16) % n.max(1) as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

pub fn number(n: f64) -> Expr {
    if n < 0.0 {
        Expr::Negate(Box::new(Expr::Number(-n)))
    } else {
        Expr::Number(n + 0.0)
    }
}

fn word(rng: &mut Rng, most: usize) -> String {
    (0..rng.below(most + 1))
        .map(|_| *rng.pick(&LETTERS))
        .collect()
}

fn json(rng: &mut Rng, depth: usize) -> String {
    let kinds = if depth > 2 { 5 } else { 7 };
    let short = |rng: &mut Rng| (*rng.pick(&["a", "B", "id", "Name", "é", ""])).to_string();
    match rng.below(kinds) {
        0 => (rng.below(2000) as f64 / 4.0 - 100.0).to_string(),
        1 => (*rng.pick(&["true", "false", "null"])).to_string(),
        2 | 3 => format!("\"{}\"", short(rng)),
        4 => " 1e2 ".to_string(),
        5 => {
            let items: Vec<String> = (0..rng.below(4)).map(|_| json(rng, depth + 1)).collect();
            format!("[{}]", items.join(", "))
        }
        _ => {
            let items: Vec<String> = (0..rng.below(4))
                .map(|_| format!("\"{}\": {}", short(rng), json(rng, depth + 1)))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
    }
}

fn string(rng: &mut Rng, before: &[Expr]) -> String {
    let earlier = before.iter().find_map(|value| match value {
        Expr::Str(text) if !text.is_empty() => Some(text),
        _ => None,
    });
    if let Some(text) = earlier
        && rng.below(2) == 0
    {
        if text.contains('/') && rng.below(3) > 0 {
            let pieces: Vec<String> = text
                .split('/')
                .map(|piece| {
                    if piece.starts_with(':') || rng.below(8) == 0 {
                        (*rng.pick(&["7", "north", "a", ""])).to_string()
                    } else {
                        piece.to_string()
                    }
                })
                .collect();
            let tail = *rng.pick(&["", "", "", "/", "/a"]);
            return pieces.join("/") + tail;
        }
        let chars: Vec<char> = text.chars().collect();
        let (a, b) = (rng.below(chars.len() + 1), rng.below(chars.len() + 1));
        let (start, end) = match rng.below(4) {
            0 => (0, a),
            1 => (a, chars.len()),
            _ => (a.min(b), a.max(b)),
        };
        return chars[start..end].iter().collect();
    }
    match rng.below(10) {
        0 => (*rng.pick(&STRINGS)).to_string(),
        1 => json(rng, 0),
        2 => {
            let pieces: Vec<&str> = (0..rng.below(4) + 1)
                .map(|_| *rng.pick(&["a", "users", ":id", ":x", "b", ""]))
                .collect();
            format!("/{}", pieces.join("/"))
        }
        3 => (rng.below(4000) as f64 / 8.0 - 200.0).to_string(),
        4 | 5 => {
            let piece = word(rng, 3);
            let times = rng.below(4) + 1;
            format!("{}{}", piece.repeat(times), word(rng, 2))
        }
        _ => word(rng, 12),
    }
}

fn some_number(rng: &mut Rng) -> f64 {
    let around = |rng: &mut Rng, most: usize| rng.below(2 * most + 1) as f64 - most as f64;
    match rng.below(10) {
        0 => *rng.pick(&NUMBERS),
        1 => around(rng, 4000) / 8.0,
        2 => around(rng, 30) / 10.0,
        3 => around(rng, 1000),
        4 => around(rng, 40) / 4.0,
        _ => around(rng, 8),
    }
}

fn value(rng: &mut Rng, ty: &Type, texts: bool, before: &[Expr], depth: usize) -> Expr {
    match ty {
        Type::Number => number(some_number(rng)),
        Type::Bool => Expr::Bool(rng.below(2) == 0),
        Type::Str => Expr::Str(string(rng, before)),
        Type::Optional(inner) => {
            if rng.below(4) == 0 {
                Expr::None
            } else {
                value(rng, inner, texts, before, depth)
            }
        }
        Type::List(inner) => {
            let items = rng.below(if depth == 0 { 9 } else { 4 });
            let few = rng.below(3) == 0;
            let made: Vec<Expr> = (0..items)
                .map(|_| match &**inner {
                    Type::Number if few => number(rng.below(3) as f64),
                    inner => value(rng, inner, texts, &[], depth + 1),
                })
                .collect();
            Expr::List(made)
        }
        Type::Named(_) => {
            let earlier = before.iter().find_map(|value| match value {
                Expr::List(items) if !items.is_empty() => Some(items),
                _ => None,
            });
            if let Some(items) = earlier
                && depth == 0
                && rng.below(2) == 0
            {
                rng.pick(items).clone()
            } else if texts {
                Expr::Str(word(rng, 2))
            } else {
                number(some_number(rng))
            }
        }
        Type::Function(params, returns) => rng.pick(&functions(params, returns)).clone(),
        other => panic!("no input of type {other}"),
    }
}

fn functions(params: &[Type], returns: &Type) -> Vec<Expr> {
    let head = format!("fn({}: number", if params.len() == 2 { "t" } else { "v" });
    let end = format!(
        "-> {}",
        if *returns == Type::Bool {
            "bool"
        } else {
            "number"
        }
    );
    FUNCTIONS
        .iter()
        .filter(|text| text.starts_with(&head) && text.contains(&end))
        .map(|text| {
            let program = Parser::parse(&format!("let f = {text}")).unwrap();
            match &program[0].1 {
                Stmt::Let(_, _, function) => function.clone(),
                _ => unreachable!(),
            }
        })
        .collect()
}

pub fn random(rng: &mut Rng, types: &[Type]) -> Vec<Expr> {
    let texts = rng.below(3) == 0 && !types.iter().any(|ty| matches!(ty, Type::Function(..)));
    let mut made: Vec<Expr> = Vec::new();
    for ty in types {
        let next = value(rng, ty, texts, &made, 0);
        made.push(next);
    }
    made
}

fn edge(ty: &Type) -> Vec<Expr> {
    let list = |items: &[f64]| Expr::List(items.iter().copied().map(number).collect());
    match ty {
        Type::Number | Type::Named(_) => NUMBERS.iter().copied().map(number).collect(),
        Type::Bool => vec![Expr::Bool(true), Expr::Bool(false)],
        Type::Str => STRINGS
            .iter()
            .map(|s| Expr::Str((*s).to_string()))
            .collect(),
        Type::Function(params, returns) => functions(params, returns),
        Type::List(inner) if **inner == Type::Str => {
            let text = |text: &&str| Expr::Str((*text).to_string());
            let list = |items: &&[&str]| Expr::List(items.iter().map(text).collect());
            TEXTS.iter().map(list).collect()
        }
        Type::List(_) => LISTS.iter().map(|items| list(items)).collect(),
        Type::Optional(inner) => {
            let mut found = vec![Expr::None];
            found.extend(edge(inner));
            found
        }
        _ => Vec::new(),
    }
}

pub fn edges(types: &[Type]) -> Vec<Vec<Expr>> {
    let mut found: Vec<Vec<Expr>> = vec![Vec::new()];
    for ty in types {
        let values = edge(ty);
        found = found
            .iter()
            .flat_map(|before| {
                values.iter().map(|value| {
                    let mut args = before.clone();
                    args.push(value.clone());
                    args
                })
            })
            .collect();
    }
    found
}
