mod grammar;
mod reader;
mod term;
mod values;

use std::collections::HashMap;
use std::time::Instant;

use grammar::Grammar;
use khipu::interpreter::{Interpreter, Value};
use khipu::parser::{Block, Expr, Parser, Stmt, Type};
use term::Terms;
use values::Values;

const WANTED: usize = 10_000;
const BUDGET: usize = 50;
const TEXTS: usize = 300;
const ROUNDS: usize = 9;

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn writers(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("fn write_"))
        .map(|rest| format!("write_{}", rest.split('(').next().unwrap()))
        .collect()
}

struct Derived {
    reader: Result<String, String>,
    rules: Vec<&'static str>,
    notes: Vec<String>,
    millis: f64,
}

fn derive(source: &str, writer: &str, bisect: bool) -> Derived {
    let started = Instant::now();
    let mut rules = Vec::new();
    let reader = Terms::new(source)
        .and_then(|terms| Grammar::of(terms, writer))
        .and_then(|mut g| {
            let made = reader::reader(&mut g, writer, bisect);
            rules = g.used.iter().copied().collect();
            made
        });
    let mut notes = Vec::new();
    let reader = reader.map(|(reader, found)| {
        notes = found
            .into_iter()
            .filter(|note| note.contains(" ends at "))
            .collect();
        reader
    });
    Derived {
        reader,
        rules,
        notes,
        millis: started.elapsed().as_secs_f64() * 1000.0,
    }
}

fn bound(name: &str, value: Expr) -> (usize, Stmt) {
    (1, Stmt::Let(name.to_string(), None, value))
}

fn flags(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.borrow().iter().collect(),
        _ => panic!("the check gives no list"),
    }
}

fn is(value: &Value) -> bool {
    matches!(value, Value::Bool(true))
}

struct Check {
    interpreter: Interpreter,
    texts: Vec<String>,
}

impl Check {
    fn ask(&mut self, given: Vec<(usize, Stmt)>, program: &Block) -> Result<Vec<Value>, String> {
        let mut whole = given;
        whole.extend(program.iter().cloned());
        self.interpreter
            .run_with_budget(&whole, BUDGET)
            .map(flags)
            .map_err(|error| error.message)
    }
}

fn parsed(source: &str) -> Block {
    Parser::parse(source).unwrap_or_else(|error| panic!("{}\n{source}", error.message))
}

fn param(terms: &Terms, writer: &str) -> Type {
    match &terms.functions[writer] {
        Expr::Function { param_types, .. } => param_types[0].clone().unwrap(),
        _ => unreachable!(),
    }
}

fn check(source: &str, writer: &str, bisect: bool) {
    let derived = derive(source, writer, bisect);
    let short = writer.trim_start_matches("write_");
    println!("\n{short}");
    println!(
        "  derived in {:.0} ms with: {}",
        derived.millis,
        derived.rules.join(", ")
    );
    let terms = Terms::new(source).unwrap();
    let ty = param(&terms, writer);
    let mut values = Values::new(&terms, source, 0x5eed_1234);
    let has_reader = derived.reader.is_ok();
    let mut whole = source.to_string();
    match &derived.reader {
        Ok(reader) => whole.push_str(&format!("\n{reader}")),
        Err(error) => println!("  no reader: {error}"),
    }
    let mut interpreter = Interpreter::new();
    if let Err(error) = interpreter.run(&parsed(&whole)) {
        println!(
            "  the reader does not load: line {}: {}",
            error.line, error.message
        );
        return;
    }
    let mut check = Check {
        interpreter,
        texts: Vec::new(),
    };
    let program = if has_reader {
        parsed(&format!(
            "let t = {writer}(x)\nlet y: any = read_{short}(t)\nlet z: any = alone_{short}(t)\n[t, y == x, z == x, z, z != none && {writer}(z) == t]"
        ))
    } else {
        parsed(&format!("[{writer}(x)]"))
    };
    let two = parsed(&format!("[x == z, {writer}(z)]"));
    let mut seen: HashMap<String, Expr> = HashMap::new();
    let mut shared: Option<(String, String, String)> = None;
    let mut ambiguous = 0;
    let (mut asked, mut right, mut alone, mut errors) = (0, 0, 0, 0);
    let mut wrong: Option<String> = None;
    let mut share = |text: &str, a: String, b: String| {
        ambiguous += 1;
        let size = |(text, a, b): &(String, String, String)| (text.len(), a.len() + b.len());
        let found = (text.to_string(), a, b);
        if shared.as_ref().is_none_or(|old| size(&found) < size(old)) {
            shared = Some(found);
        }
    };
    while check.texts.len() < WANTED && asked < 60 * WANTED {
        asked += 1;
        let value = values.value(&ty, asked % 2 == 0, 0);
        let answers = match check.ask(vec![bound("x", value.clone())], &program) {
            Ok(answers) => answers,
            Err(error) if error.contains("requires") => continue,
            Err(error) => {
                errors += 1;
                wrong.get_or_insert(error);
                continue;
            }
        };
        let text = answers[0].to_string();
        if has_reader {
            right += usize::from(is(&answers[1]));
            alone += usize::from(is(&answers[2]));
            if !is(&answers[1]) {
                if is(&answers[4]) {
                    let shown = check
                        .interpreter
                        .run(&vec![(1, Stmt::Expr(value.clone()))])
                        .unwrap()
                        .unwrap()
                        .to_string();
                    share(&text, shown, answers[3].to_string());
                } else {
                    wrong.get_or_insert_with(|| format!("{text:?} is read as {}", answers[3]));
                }
            }
        }
        let near = values.near(&value, &ty, asked % 2 == 0);
        let mut others = vec![near];
        if let Some(earlier) = seen.get(&text) {
            others.push(earlier.clone());
        }
        for other in others {
            let given = vec![bound("x", value.clone()), bound("z", other.clone())];
            if let Ok(told) = check.ask(given, &two)
                && !is(&told[0])
                && told[1].to_string() == text
            {
                let shown = parsed("[x, z]");
                let given = vec![bound("x", value.clone()), bound("z", other)];
                let both = check.ask(given, &shown).unwrap();
                share(&text, both[0].to_string(), both[1].to_string());
            }
        }
        seen.insert(text.clone(), value);
        check.texts.push(text);
    }
    println!(
        "  {} values of {asked} made, {errors} stopped with an error",
        check.texts.len()
    );
    if let Some((text, a, b)) = &shared {
        println!("  two values with one text, {ambiguous} times, the shortest:");
        println!("    {a}\n    {b}\n    {text:?}");
        for note in &derived.notes {
            println!("  the reader assumes that {note}");
        }
    }
    if !has_reader {
        return;
    }
    println!("  read back: {right}, by the parser alone: {alone}");
    if let Some(wrong) = &wrong {
        println!("  for example {wrong}");
    }
    let program = parsed(&format!(
        "let y: any = read_{short}(t)\nlet z: any = alone_{short}(t)\n[y != none, y == none || {writer}(y) == t, z != none, z == none || {writer}(z) == t, z]"
    ));
    let (mut read, mut wrong, mut loose, mut stopped) = (0, 0, 0, 0);
    let mut example: Option<String> = None;
    for text in std::mem::take(&mut check.texts) {
        let changed = values.changed(&text);
        match check.ask(vec![bound("t", Expr::Str(changed.clone()))], &program) {
            Ok(answers) => {
                read += usize::from(is(&answers[0]));
                wrong += usize::from(!is(&answers[1]));
                if !is(&answers[3]) {
                    loose += 1;
                    if example.as_ref().is_none_or(|old| changed.len() < old.len()) {
                        example = Some(changed);
                    }
                }
            }
            Err(error) => {
                stopped += 1;
                example.get_or_insert(error);
            }
        }
    }
    println!(
        "  changed texts: {} refused, {read} are the text of another value, {stopped} stopped with an error, {wrong} wrong",
        WANTED - read - stopped
    );
    println!(
        "  by the parser alone: {loose} wrong {}",
        example.map_or(String::new(), |e| format!("({e:?})"))
    );
}

fn speed(source: &str, hand: &str, writer: &str) {
    let short = writer.trim_start_matches("write_");
    let Ok(reader) = derive(source, writer, false).reader else {
        println!("{short}: no reader");
        return;
    };
    let ways = [
        format!("read_{short}"),
        format!("alone_{short}"),
        format!("hand_{short}"),
    ];
    let mut whole = format!("{source}\n{hand}\n{reader}\nlet texts: list<string> = []\n");
    for way in &ways {
        whole.push_str(&format!(
            "fn go_{way}(times: number) -> number {{\n    let n = 0\n    for i in range(times) {{\n        for t in texts {{\n            if {way}(t) != none {{\n                n = n + 1\n            }}\n        }}\n    }}\n    return n\n}}\n"
        ));
    }
    let mut interpreter = Interpreter::new();
    if let Err(error) = interpreter.run(&parsed(&whole)) {
        println!("{short}: line {}: {}", error.line, error.message);
        return;
    }
    let terms = Terms::new(source).unwrap();
    let ty = param(&terms, writer);
    let mut values = Values::new(&terms, source, 0x51ee_d017);
    let add = parsed(&format!(
        "let t = {writer}(x)\nlet both = {} != none && {} != none\nif both {{ push(texts, t) }}\nt.len()",
        format_args!("{}(t)", ways[0]),
        format_args!("{}(t)", ways[2])
    ));
    let (mut count, mut letters) = (0, 0.0);
    while count < TEXTS {
        let mut program = vec![bound("x", values.value(&ty, count % 2 == 0, 0))];
        program.extend(add.iter().cloned());
        if let Ok(Some(Value::Number(size))) = interpreter.run(&program) {
            count += 1;
            letters += size;
        }
    }
    let mut time = |way: &str, times: usize| {
        let program = parsed(&format!("go_{way}({times})"));
        let started = Instant::now();
        let read = interpreter.run(&program).unwrap().unwrap();
        let micros = started.elapsed().as_secs_f64() * 1e6;
        let Value::Number(read) = read else {
            unreachable!()
        };
        micros / read
    };
    let mut times = [1usize; 3];
    for (way, times) in ways.iter().zip(&mut times) {
        time(way, 2);
        *times = ((30_000.0 / (time(way, 1) * TEXTS as f64)).ceil() as usize).max(1);
    }
    let mut found = [Vec::new(), Vec::new(), Vec::new()];
    for round in 0..ROUNDS {
        for k in 0..3 {
            let at = (k + round) % 3;
            found[at].push(time(&ways[at], times[at]));
        }
    }
    println!(
        "{short}: {TEXTS} texts of {:.0} characters",
        letters / TEXTS as f64
    );
    for (way, mut each) in ways.iter().zip(found) {
        each.sort_by(f64::total_cmp);
        println!(
            "  {way}: {:.2} us ({:.2} to {:.2})",
            each[ROUNDS / 2],
            each[0],
            each[ROUNDS - 1]
        );
    }
}

fn grow(source: &str, writer: &str) {
    let short = writer.trim_start_matches("write_");
    let Ok(reader) = derive(source, writer, false).reader else {
        return;
    };
    let terms = Terms::new(source).unwrap();
    let ty = param(&terms, writer);
    let mut values = Values::new(&terms, source, 0x6120_3355);
    let mut interpreter = Interpreter::new();
    interpreter
        .run(&parsed(&format!("{source}\n{reader}")))
        .unwrap();
    let mut shown = Vec::new();
    for size in [250, 500, 1000, 2000] {
        let value = match &ty {
            Type::List(inner) => {
                Expr::List((0..size).map(|_| values.value(inner, false, 1)).collect())
            }
            Type::Bytes => {
                let items = (0..size)
                    .map(|_| Expr::Number(values.below(256) as f64))
                    .collect();
                let bytes = Box::new(Expr::Variable("bytes".to_string()));
                Expr::Call(bytes, vec![Expr::List(items)])
            }
            Type::Str => Expr::Str("word 7 ".repeat(size)),
            _ => return,
        };
        interpreter.run(&vec![bound("x", value)]).unwrap();
        let size = interpreter.run(&parsed(&format!("let t = {writer}(x)\nt.len()")));
        let Ok(Some(Value::Number(letters))) = size else {
            return;
        };
        let program = parsed(&format!("alone_{short}(t) != none"));
        let mut each: Vec<f64> = (0..ROUNDS)
            .map(|_| {
                let started = Instant::now();
                assert!(is(&interpreter.run(&program).unwrap().unwrap()));
                started.elapsed().as_secs_f64() * 1e9 / letters
            })
            .collect();
        each.sort_by(f64::total_cmp);
        shown.push(format!(
            "{letters} characters {:.0} ns each",
            each[ROUNDS / 2]
        ));
    }
    println!("{short}: {}", shown.join(", "));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["derive", file, writer] => match derive(&read(file), writer, false).reader {
            Ok(reader) => print!("{reader}"),
            Err(error) => println!("no reader: {error}"),
        },
        ["check", file, rest @ ..] => {
            let source = read(file);
            let bisect = rest.contains(&"bisect");
            let named: Vec<&&str> = rest.iter().filter(|word| **word != "bisect").collect();
            for writer in writers(&source) {
                if named.is_empty() || named.contains(&&writer.as_str()) {
                    check(&source, &writer, bisect);
                }
            }
        }
        ["speed", file, hand] => {
            let (source, hand) = (read(file), read(hand));
            for writer in writers(&source) {
                speed(&source, &hand, &writer);
            }
            for writer in writers(&source) {
                grow(&source, &writer);
            }
        }
        _ => println!(
            "backwards derive <file> <writer> | check <file> [<writer>...] [bisect] | speed <file> <by hand>"
        ),
    }
}
