use std::process::Command;

use khipu::interpreter::Interpreter;
use khipu::lexer::lex;
use khipu::parser::Parser;

fn resident_kb() -> u64 {
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap()
}

#[test]
fn ten_thousand_gets_and_sets_do_not_grow_memory() {
    let Ok(url) = std::env::var("KHIPU_REDIS_URL") else {
        println!("skipped: set KHIPU_REDIS_URL to run against a real Redis");
        return;
    };
    let mut interpreter = Interpreter::new();
    let mut run = |source: &str| {
        let program = Parser::new(lex(source).unwrap()).parse_program().unwrap();
        interpreter.run(&program).unwrap();
    };
    run(&format!(
        "let r = Redis.connect(\"{url}\")\nfn calls(n: number) {{\n    for i in range(n) {{\n        r.set(\"khipu:memory\", i)\n        assert_eq(r.get(\"khipu:memory\"), i.to_string())\n    }}\n}}"
    ));
    run("calls(1000)");
    let before = resident_kb();
    run("calls(10000)");
    let after = resident_kb();
    assert!(
        after < before + 8 * 1024,
        "resident memory grew from {before} KB to {after} KB over 10 000 gets and sets"
    );
    run("r.del(\"khipu:memory\")");
    println!("resident memory {before} KB before and {after} KB after 10 000 gets and sets");
}
