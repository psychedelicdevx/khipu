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
fn ten_thousand_queries_do_not_grow_memory() {
    let Ok(url) = std::env::var("KHIPU_POSTGRES_URL") else {
        println!("skipped: set KHIPU_POSTGRES_URL to run against a real Postgres");
        return;
    };
    let mut interpreter = Interpreter::new();
    let mut run = |source: &str| {
        let program = Parser::new(lex(source).unwrap()).parse_program().unwrap();
        interpreter.run(&program).unwrap();
    };
    run(&format!(
        "let db = Postgres.connect(\"{url}\")\nfn queries(n: number) {{\n    for i in range(n) {{\n        let row = db.one(\"select $1::int as n, $2::text as label, array[1, 2, 3] as list\", [i, \"row\"])\n        assert_eq(row.n, i)\n    }}\n}}"
    ));
    run("queries(1000)");
    let before = resident_kb();
    run("queries(10000)");
    let after = resident_kb();
    assert!(
        after < before + 8 * 1024,
        "resident memory grew from {before} KB to {after} KB over 10 000 queries"
    );
    println!("resident memory {before} KB before and {after} KB after 10 000 queries");
}
