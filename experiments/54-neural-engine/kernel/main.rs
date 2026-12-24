use khipu::kernel::{Builtins, Outer, Source, assumed_signature, has_loop, lower};
use khipu::parser::{Expr, Parser, Stmt};

fn main() {
    let mut words = std::env::args().skip(1);
    let path = words.next().expect("a program");
    let wanted = words.next().expect("a function");
    let text = std::fs::read_to_string(&path).expect("a readable program");
    let program = Parser::parse(&text).unwrap_or_else(|_| panic!("{path} does not parse"));
    let kind = |_: &str| None;
    for (_, statement) in program {
        let Stmt::Let(_, _, Expr::Function { name, params, param_types, returns, body, .. }) = statement else {
            continue;
        };
        if name != wanted {
            continue;
        }
        let source = Source { name, params, param_types, returns, looping: has_loop(&body), body, captures: Vec::new() };
        let outer = Outer::new(Builtins::ALL, &kind, &[]);
        let signature = assumed_signature(&source, &outer).unwrap_or_else(|why| panic!("{why:?}"));
        let kernel = lower(&source, &signature, &|_| None, &outer, true).unwrap_or_else(|why| panic!("{why:?}"));
        println!("{:?}\n{:?}", kernel.locals, kernel.body);
        return;
    }
    panic!("no function {wanted}");
}
