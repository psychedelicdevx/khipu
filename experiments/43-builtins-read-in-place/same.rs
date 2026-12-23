use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use khipu::interpreter::Interpreter;
use khipu::library::natives;
use khipu::parser::Parser;
use khipu::value::{List, Value, charged};

struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    fn text(&mut self) -> String {
        const PARTS: &[&str] = &[
            "", "a", "b", "aa", "aba", " ", "  ", "\t", "\n", "\r\n", ",", ",,", "-", "é", "e\u{301}",
            "日本語", "ß", "İ", "ΑΣ", "ǅ", "🧶", "\u{a0}", "&", "<", "\"", "'", "0", "12.5", "-3", "1e3",
            "inf", "NaN", "/", ":id", "the quick brown fox jumps over the lazy dog ",
        ];
        let long = if self.below(12) == 0 { 60 } else { 7 };
        (0..self.below(long)).map(|_| self.pick(PARTS)).collect()
    }

    fn number(&mut self) -> f64 {
        const NUMBERS: &[f64] = &[
            0.0, -0.0, 0.5, -0.5, 1.5, -2.5, 255.0, 256.0, 1e15, 1e16, -1e300, 5e-324,
            f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 9.007_199_254_740_993e15,
        ];
        match self.below(4) {
            0 => self.pick(NUMBERS),
            _ => self.below(24) as f64 - 8.0,
        }
    }

    fn list(&mut self, depth: usize) -> Value {
        let size = if self.below(8) == 0 { self.below(300) } else { self.below(9) };
        match self.below(9) {
            0 | 1 => Value::list((0..size).map(|_| Value::Number(self.number())).collect()),
            2 | 3 => Value::list((0..size).map(|_| Value::text(self.text())).collect()),
            4 => Value::list((0..size).map(|_| Value::Bool(self.below(2) == 0)).collect()),
            5 => Value::range(self.below(9) as i64 - 4, self.below(30) as i64 - 4),
            6 => {
                let numbers = (0..size).map(|_| Value::Number(self.number())).collect();
                Value::from_list(List::Values(numbers))
            }
            7 => Value::from_list(List::Bools(Vec::new())),
            _ => {
                let list = Value::list((0..size.min(12)).map(|_| self.value(depth + 1)).collect());
                if let Value::List(items) = &list
                    && self.below(6) == 0
                {
                    items.borrow_mut().push(list.clone());
                }
                list
            }
        }
    }

    fn value(&mut self, depth: usize) -> Value {
        match self.below(if depth > 3 { 5 } else { 8 }) {
            0 => Value::Number(self.number()),
            1 | 2 => Value::text(self.text()),
            3 => Value::Bool(self.below(2) == 0),
            4 => Value::None,
            5 => Value::Bytes(Rc::new(self.text().into_bytes())),
            6 => self.list(depth),
            _ => {
                let names = ["id", "name", "tags", "é", ""];
                let count = self.below(names.len() + 1);
                Value::record(names[..count].iter().map(|name| ((*name).into(), self.value(depth + 1))).collect())
            }
        }
    }

    fn argument(&mut self, kind: char, before: &[Value]) -> Value {
        if self.below(14) == 0 {
            return self.value(0);
        }
        match kind {
            't' => Value::text(self.text()),
            'p' => match before.first() {
                Some(Value::Str(whole)) if self.below(2) == 0 && !whole.is_empty() => {
                    let chars: Vec<char> = whole.chars().collect();
                    let from = self.below(chars.len());
                    let to = from + self.below((chars.len() - from).min(4) + 1);
                    Value::text(chars[from..to].iter().collect())
                }
                _ => Value::text(self.text()),
            },
            'i' => match before.first() {
                Some(Value::List(list)) if self.below(2) == 0 && !list.borrow().is_empty() => {
                    let at = self.below(list.borrow().len());
                    list.borrow().get(at).unwrap()
                }
                _ => self.value(0),
            },
            'n' => Value::Number(self.number()),
            'l' => self.list(0),
            'k' => match before.first() {
                Some(Value::List(list)) => {
                    let (size, words) = (list.borrow().len(), self.below(2) == 0);
                    let key = |_| if words { Value::text(self.text()) } else { Value::Number(self.number()) };
                    Value::list((0..size).map(key).collect())
                }
                _ => self.list(0),
            },
            'b' => Value::Bytes(Rc::new(self.text().into_bytes())),
            'm' => Value::str(self.pick(&["sqrt", "floor", "round", "log", "exp", "pow", "atan2", "é"])),
            'f' => Value::str(self.pick(&["same.tmp/a", "same.tmp/b", "same.tmp/none/c", "same.tmp"])),
            'r' => Value::record(vec![("cookie".into(), Value::text(format!("a=1; b={}", self.text())))]),
            _ => self.value(0),
        }
    }
}

fn form(value: &Value) -> String {
    match value {
        Value::List(list) => match &*list.borrow() {
            List::Values(_) => "values",
            List::Numbers(_) => "numbers",
            List::Bools(_) => "bools",
            List::Range(..) => "range",
        }
        .to_string(),
        other => other.type_name().to_string(),
    }
}

const CALLS: &[(&str, &str)] = &[
    ("upper#", "t"), ("lower#", "t"), ("trim#", "t"), ("split#", "tp"), ("chars#", "t"), ("lines#", "t"),
    ("contains#", "tp"), ("contains#", "li"), ("starts_with#", "tp"), ("ends_with#", "tp"),
    ("replace#", "tpt"), ("replace#", "tpp"), ("index_of#", "tp"), ("index_of#", "li"),
    ("slice#", "tnn"), ("slice#", "lnn"), ("slice#", "bnn"), ("repeat#", "tn"), ("to_number#", "t"),
    ("to_string#", "v"), ("show#", "v"), ("contract#", "t"), ("pop#", "l"), ("insert#", "lni"),
    ("remove#", "ln"), ("join#", "lt"), ("reversed#", "l"), ("sorted#", "l"), ("sort_by_keys#", "lk"),
    ("concat#", "ll"), ("math#", "mn"), ("math2#", "mnn"), ("sum#", "l"), ("min#", "l"), ("max#", "l"),
    ("first#", "l"), ("last#", "l"), ("bytes_text#", "b"), ("string_bytes#", "t"), ("bytes_from#", "l"),
    ("len", "v"), ("keys", "v"), ("push", "li"), ("assert_eq", "vv"), ("print", "vt"), ("match_path#", "tt"),
    ("write_file#", "ft"), ("append_file#", "ft"), ("read_file#", "f"), ("read_bytes#", "f"),
    ("write_bytes#", "fb"), ("file_exists#", "f"), ("delete_file#", "f"), ("list_dir#", "f"), ("env#", "t"),
    ("cookie_parse#", "r"), ("cookie_set#", "rttr"), ("limit_address#", "t"), ("auth_equal#", "tp"),
    ("log_level#", "t"),
];

const PROGRAMS: &[&str] = &[
    "T[N]", "let n = 0\nfor c in T { n = n + len(c) }\nn", "Html.escape(T)", "\"${T}-${N}-${[T, N]}\"",
    "T.split(P).map(fn(s) { return s.trim() }).join(P)", "T.chars().sort_by(fn(c) { return c })",
    "T.slice(N, N) + T", "let a = T\nlet b = a.trim()\nb = b + P\n[a, b, T == P]", "T.replace(P, \"-\") + P",
    "T.lines().filter(fn(s) { return s.contains(P) }).len()",
];

fn quoted(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$");
    format!("\"{}\"", escaped.replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t"))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (calls, programs): (usize, usize) = (args[1].parse().unwrap(), args[2].parse().unwrap());
    let mut dice = Dice(args[3].parse().unwrap());
    std::panic::set_hook(Box::new(|_| {}));
    std::fs::create_dir_all("same.tmp").unwrap();
    for at in 0..calls {
        let (name, kinds) = CALLS[at % CALLS.len()];
        let native = natives().find(|native| native.name == name).expect(name);
        let mut args = Vec::new();
        for kind in kinds.chars() {
            let next = dice.argument(kind, &args);
            args.push(next);
        }
        println!("{name} {args:?}");
        let before = charged();
        let result = catch_unwind(AssertUnwindSafe(|| (native.function)(&args)));
        let work = charged() - before;
        match result {
            Ok(Ok(value)) => println!("  {} {value:?} {work}", form(&value)),
            Ok(Err(message)) => println!("  error {message:?} {work}"),
            Err(_) => println!("  panic {work}"),
        }
        println!("  {:?}", args.iter().map(form).collect::<Vec<_>>());
        println!("  {args:?}");
    }
    for at in 0..programs {
        let (whole, number) = (dice.text(), dice.below(20) as f64 - 3.0);
        let part = dice.text();
        let source = PROGRAMS[at % PROGRAMS.len()].replace('P', "Q");
        let source = format!("let T = {}\nlet Q = {}\nlet N: any = {number}\n{source}\n", quoted(&whole), quoted(&part));
        let source = source.replace("N: any = -", "N: any = 0 - ");
        let program = match Parser::parse(&source) {
            Ok(program) => program,
            Err(error) => panic!("{}\n{source}", error.message),
        };
        let before = charged();
        let result = Interpreter::new().run_main(&program);
        let work = charged() - before;
        match result {
            Ok(value) => println!("{source}  {value:?} {work}"),
            Err(error) => println!("{source}  error {} {:?} {work}", error.line, error.message),
        }
    }
    std::fs::remove_dir_all("same.tmp").unwrap();
}
