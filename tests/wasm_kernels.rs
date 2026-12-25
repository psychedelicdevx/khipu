use std::process::Command;

use khipu::interpreter::{Interpreter, Value};
use khipu::kernel::{
    ClosureVar, Elem, Kind, LoopSource, Place, Source, group, group_all, group_loop, top_level,
};
use khipu::lexer::lex;
use khipu::parser::Parser;
use khipu::wasmgen::module;

const PROGRAM: &str = "fn fib(n) {\n    if n < 2 {\n        return n\n    }\n    return fib(n - 1) + fib(n - 2)\n}\nfn work(n) {\n    let a = 0\n    let b = 1\n    let i = 0\n    while i < n {\n        a = a + b\n        b = b + 1\n        i = i + 1\n    }\n    return a % 1000\n}\nfn rem(a, b) {\n    return a % b\n}\nfn is_even(n: number) -> bool {\n    if n == 0 {\n        return true\n    }\n    return is_odd(n - 1)\n}\nfn is_odd(n: number) -> bool {\n    if n == 0 {\n        return false\n    }\n    return is_even(n - 1)\n}\nfn pick(flag: bool, a: number, b: number) -> number {\n    if flag && a > b || !flag && a < b {\n        return a\n    }\n    return b\n}\nfn count(limit: number) -> number {\n    let total = 0\n    let i = 0\n    while true {\n        i = i + 1\n        if i > limit {\n            break\n        }\n        if i % 2 == 0 {\n            continue\n        }\n        total = total + i\n    }\n    return total\n}\nfn forever(n) {\n    return forever(n + 1)\n}\nfn shout(s) {\n    return s + \"!\"\n}";

const CALLS: &[(&str, &[f64])] = &[
    ("fib", &[20.0]),
    ("work", &[1000.0]),
    ("rem", &[7.0, 3.0]),
    ("rem", &[-7.0, 3.0]),
    ("rem", &[7.5, 2.0]),
    ("rem", &[1e300, 7.0]),
    ("rem", &[5.0, 0.0]),
    ("rem", &[-4.0, 2.0]),
    ("rem", &[-0.0, 3.0]),
    ("rem", &[4.0, f64::INFINITY]),
    ("rem", &[1e300, 1e-300]),
    ("rem", &[123_456.789, 0.001]),
    ("rem", &[-1e300, 7.0]),
    ("rem", &[f64::INFINITY, 7.0]),
    ("is_even", &[11.0]),
    ("is_odd", &[11.0]),
    ("pick", &[1.0, 3.0, 2.0]),
    ("pick", &[0.0, 3.0, 2.0]),
    ("count", &[10.0]),
];

fn interpreted(call: &str) -> String {
    let source = format!("{PROGRAM}\n{call}");
    let block = Parser::new(lex(&source).unwrap()).parse_program().unwrap();
    match Interpreter::new().run_main(&block).unwrap() {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => f64::from(b).to_string(),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn emitted_webassembly_matches_the_interpreter() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("node is not installed, skipping the WebAssembly check");
        return;
    }
    let block = Parser::new(lex(PROGRAM).unwrap()).parse_program().unwrap();
    let sources = top_level(&block);
    let kernels = group_all(&sources, &[], &[], khipu::kernel::Builtins::ALL);
    let names: Vec<&str> = kernels.iter().map(|k| k.name.as_str()).collect();
    assert!(names.contains(&"fib") && names.contains(&"forever"));
    assert!(
        !names.contains(&"shout"),
        "a string function must not qualify"
    );
    let (bytes, exports) = module(&kernels).unwrap();

    let dir = std::env::temp_dir().join(format!("khipu-wasm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kernels.wasm");
    std::fs::write(&path, &bytes).unwrap();

    let index_of = |name: &str| exports.iter().position(|e| e.name == name).unwrap();
    let mut requests = Vec::new();
    for (name, args) in CALLS {
        let shown: Vec<String> = args
            .iter()
            .map(|a| {
                if a.is_infinite() {
                    "Infinity".to_string()
                } else {
                    format!("{a:?}")
                }
            })
            .collect();
        requests.push(format!("[{}, [{}]]", index_of(name), shown.join(",")));
    }
    requests.push(format!("[{}, [0]]", index_of("forever")));
    let script = format!(
        "const bytes = require('fs').readFileSync(process.argv[1]);\
         const m = new WebAssembly.Module(bytes);\
         const i = new WebAssembly.Instance(m, {{}});\
         const out = [{}].map(([k, args]) => {{\
             const r = i.exports['k' + k](...args);\
             const e = i.exports.error.value; i.exports.error.value = 0;\
             return (Object.is(r, -0) ? '-0' : String(r)) + '|' + e;\
         }});\
         console.log(out.join('\\n'));",
        requests.join(",")
    );
    let output = Command::new("node")
        .arg("-e")
        .arg(&script)
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "node failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lines: Vec<&str> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .collect();
    assert_eq!(lines.len(), CALLS.len() + 1);
    for ((name, args), line) in CALLS.iter().zip(&lines) {
        let shown: Vec<String> = args
            .iter()
            .zip(
                sources
                    .iter()
                    .find(|s| s.name == *name)
                    .unwrap()
                    .param_types
                    .iter(),
            )
            .map(|(a, ty)| match ty {
                Some(khipu::parser::Type::Bool) => (*a != 0.0).to_string(),
                _ if a.is_infinite() => "1 / 0".to_string(),
                _ if *a == 0.0 && a.is_sign_negative() => "-0".to_string(),
                _ => a.to_string(),
            })
            .collect();
        let call = format!("{name}({})", shown.join(", "));
        let want = interpreted(&call);
        let (got, error) = line.split_once('|').unwrap();
        let same = got.parse::<f64>().unwrap().to_bits() == want.parse::<f64>().unwrap().to_bits();
        assert!(
            same && error == "0",
            "{call}: wasm {got} (error {error}), interpreter {want}"
        );
    }
    assert_eq!(
        lines[CALLS.len()],
        "NaN|1",
        "runaway recursion must set the error flag"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn list_global_and_none_kernels_are_refused_rather_than_emitted() {
    let program = "fn count(flags: list<bool>) -> number {\n    let n = 0\n    for flag in flags {\n        if flag {\n            n = n + 1\n        }\n    }\n    return n\n}\nfn grow(xs: list<number>) -> number {\n    push(xs, 1)\n    return len(xs)\n}\nfn bump() -> number {\n    counter = counter + 1\n    return counter\n}\nfn quiet(n: number) {\n    let m = n + 1\n}";
    let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
    let sources = top_level(&block);
    let find = |name: &str| sources.iter().find(|s| s.name == name).cloned();
    let globals = |name: &str| (name == "counter").then_some(khipu::kernel::Kind::Num);
    for root in ["count", "grow", "bump", "quiet"] {
        let kernels = group(root, &find, &[], khipu::kernel::Builtins::ALL, &globals).unwrap();
        assert!(
            module(&kernels).is_err(),
            "{root} must be refused by the WebAssembly backend"
        );
    }
}

#[test]
fn a_loop_over_a_list_of_lists_is_refused_rather_than_emitted() {
    let program = "for i in range(2) {\n    total = total + rows[i][i]\n}";
    let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
    let (line, stmt) = block[0].clone();
    let source = LoopSource {
        owner: "main".to_string(),
        line,
        index: 0,
        stmt,
        vars: vec![
            ("rows".to_string(), Place::Local(0)),
            ("total".to_string(), Place::Local(1)),
        ],
        tier: std::cell::Cell::new(khipu::native::Tier::default()),
        woven: std::cell::Cell::default(),
    };
    let kinds = [Kind::List(Elem::List), Kind::Num];
    let kernels = group_loop(
        &source,
        &kinds,
        &|_| None,
        &[],
        khipu::kernel::Builtins::ALL,
        &|_| None,
        &[],
    )
    .unwrap();
    assert!(
        module(&kernels).is_err(),
        "a list of lists must be refused by the WebAssembly backend"
    );
}

#[test]
fn a_loop_over_a_list_of_structs_is_refused_rather_than_emitted() {
    let program = "for p in ps {\n    p.x = p.x + 1\n    total = total + p.x\n}";
    let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
    let (line, stmt) = block[0].clone();
    let source = LoopSource {
        owner: "main".to_string(),
        line,
        index: 0,
        stmt,
        vars: vec![
            ("ps".to_string(), Place::Local(0)),
            ("total".to_string(), Place::Local(1)),
        ],
        tier: std::cell::Cell::new(khipu::native::Tier::default()),
        woven: std::cell::Cell::default(),
    };
    let layouts = [("P".to_string(), vec![("x".to_string(), Kind::Num)])];
    let kinds = [Kind::List(Elem::Struct(0)), Kind::Num];
    let kernels = group_loop(
        &source,
        &kinds,
        &|_| None,
        &layouts,
        khipu::kernel::Builtins::ALL,
        &|_| None,
        &[],
    )
    .unwrap();
    assert!(
        module(&kernels).is_err(),
        "a list of structs must be refused by the WebAssembly backend"
    );
}

#[test]
fn a_loop_that_calls_a_closure_is_refused_rather_than_emitted() {
    let maker = "let tick = fn() {\n    count = count + 1\n    return count\n}";
    let block = Parser::new(lex(maker).unwrap()).parse_program().unwrap();
    let khipu::parser::Stmt::Let(_, _, khipu::parser::Expr::Function { body, .. }) = &block[0].1
    else {
        unreachable!()
    };
    let closure = ClosureVar {
        name: "tick".to_string(),
        var: 1,
        source: std::rc::Rc::new(Source {
            name: "tick".to_string(),
            params: Vec::new(),
            param_types: Vec::new(),
            defaults: Vec::new(),
            returns: None,
            body: std::sync::Arc::clone(body),
            looping: false,
            captures: vec!["count".to_string()],
        }),
        kinds: vec![Some(Kind::Num)],
    };
    let program = "for i in range(10) {\n    last = tick()\n}";
    let block = Parser::new(lex(program).unwrap()).parse_program().unwrap();
    let (line, stmt) = block[0].clone();
    let source = LoopSource {
        owner: "main".to_string(),
        line,
        index: 0,
        stmt,
        vars: vec![
            ("last".to_string(), Place::Local(0)),
            ("tick".to_string(), Place::Local(1)),
        ],
        tier: std::cell::Cell::new(khipu::native::Tier::default()),
        woven: std::cell::Cell::default(),
    };
    let kernels = group_loop(
        &source,
        &[Kind::Num, Kind::Closure],
        &|_| None,
        &[],
        khipu::kernel::Builtins::ALL,
        &|_| None,
        &[closure],
    )
    .unwrap();
    assert_eq!(
        kernels.len(),
        2,
        "the closure is a kernel of the loop's group"
    );
    assert!(
        module(&kernels).is_err(),
        "a loop that calls a closure must be refused by the WebAssembly backend"
    );
}

#[test]
fn a_page_hands_a_loop_with_one_variable_its_result() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("node is not installed, skipping the page check");
        return;
    }
    let source = "let low = 0
for i in range(5) {
    low = low + 0.5
}
let k = 10
while k > 3 {
    k = k - 2
}
let a = 1
let b = 2
while a < 4 {
    a = a + 1
    b = b * 3
}
let one = 0
for i in range(4) {
    one = one + 0.25
}
fn half(n: number) -> number {
    return n / 2
}
";
    let block = Parser::new(lex(source).unwrap()).parse_program().unwrap();
    let page = khipu::web::page("loops", source, &[], &block);
    let path = std::env::temp_dir().join(format!("khipu-page-{}.html", std::process::id()));
    std::fs::write(&path, page).unwrap();
    let script = r#"
        const html = require("fs").readFileSync(process.argv[1], "utf8");
        const text = (from, to) => html.slice(html.indexOf(from), html.indexOf(to, html.indexOf(from)));
        const kernels = /const kernels = "([^"]*)"/.exec(html)[1];
        const table = JSON.parse(/const table = (.*);/.exec(html)[1]);
        const compiled = new WebAssembly.Instance(new WebAssembly.Module(Buffer.from(kernels, "base64"))).exports;
        const khipu = { memory: new WebAssembly.Memory({ initial: 1 }) };
        const env = new Function("compiled", "khipu", "data", "let failed = 0;" + text("const env = {", "const { instance }") + "return env;")(compiled, khipu, { table });
        const slots = new Float64Array(khipu.memory.buffer, 0, 16);
        const names = table.map(([name]) => name.split("\u0000")[1] ?? name);
        const start = { 2: [0], 6: [10], 11: [1, 2], 16: [0], half: [3] };
        const shown = table.map(([, arity], index) => {
            slots.set(start[names[index]]);
            const returned = env.native_call(index, arity, 0, 0);
            return names[index] + ": " + Array.from(slots.slice(0, arity)).join(" ") + "|" + returned + "|" + env.native_failed();
        });
        console.log(shown.join("\n"));
    "#;
    let output = Command::new("node")
        .args(["-e", script])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "half: 3|1.5|0\n2: 2.5|0|0\n6: 2|0|0\n11: 4 54|0|0\n16: 1|0|0\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_page_prints_what_the_program_prints() {
    let runtime = concat!(env!("CARGO_MANIFEST_DIR"), "/playground/khipu.wasm");
    let node = Command::new("node").arg("--version").output();
    let (Ok(runtime), Ok(_)) = (std::fs::read(runtime), node) else {
        eprintln!("node or playground/khipu.wasm is missing, skipping the whole page");
        return;
    };
    let source = "fn first(n: number) -> number {
    let k = 0
    while true {
        k = k + 1
        if k * k > n {
            return k
        }
    }
    return 0
}
fn say(text: string, n: number) -> string {
    let sum = 0
    for i in range(n) {
        sum = sum + i
    }
    return text + sum.to_string()
}
fn down(n: number) -> number {
    if n == 0 {
        return 1
    }
    return down(n - 1)
}
let half = 0
for i in range(7) {
    if i == 5 {
        break
    }
    half = half + i / 2
}
let one = 0
for i in range(4) {
    one = one + 0.25
}
let even = true
for i in range(3) {
    even = !even
}
let xs = [0]
for i in range(3) {
    push(xs, i)
}
let text = \"\"
for i in range(3) {
    text = text + \"a\"
}
let deep = 0
for i in range(3) {
    deep = deep + down(i * 100)
}
print(first(50), say(\"b\", 5), half, one, even, xs, text, deep)
for i in range(5) {
    deep = deep + down(i * 3000)
}
";
    let block = Parser::new(lex(source).unwrap()).parse_program().unwrap();
    let page = khipu::web::page("page", source, &runtime, &block);
    let path = std::env::temp_dir().join(format!("khipu-whole-page-{}.html", std::process::id()));
    std::fs::write(&path, page).unwrap();
    let script = r#"
        const html = require("fs").readFileSync(process.argv[1], "utf8");
        const text = (from, to) => html.slice(html.indexOf(from) + from.length, html.indexOf(to, html.indexOf(from)));
        const data = new Function(text("<script>", "const worker") + "return { program, runtime, kernels, table };")();
        const self = { postMessage: (shown) => process.stdout.write(shown.replace("\u0000", "")) };
        new Function("self", new Function("return `" + text("new Blob([`", "`], {") + "`")())(self);
        self.onmessage({ data });
    "#;
    let output = Command::new("node")
        .args(["-e", script])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(
        shown.starts_with("8 b10 5 1 false [0, 0, 1, 2] aaa 3\nerror[K403]: too much recursion"),
        "after a change to src/, run scripts/build-playground.sh first\n{shown}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
