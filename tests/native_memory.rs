use std::process::Command;

use khipu::interpreter::Interpreter;
use khipu::lexer::lex;
use khipu::parser::Parser;

const ROUNDS: &str = "fn point(x, y) {\n    return { x: x, y: y }\n}\nfn grow(xs: list<number>, n: number) -> number {\n    push(xs, n)\n    return len(xs)\n}\nfn rounds(n: number) -> number {\n    let total = 0\n    for i in range(n) {\n        let label = \"round\"\n        let p = point(i, i + 1)\n        let xs = [1, 2]\n        total = total + grow(xs, p.x) + p.y\n        for k in range(3) {\n            total = total + xs[k % 2]\n        }\n    }\n    return total\n}";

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
fn crossing_into_native_code_does_not_grow_memory() {
    let mut interpreter = Interpreter::new();
    let run = |interpreter: &mut Interpreter, source: &str| {
        let program = Parser::new(lex(source).unwrap()).parse_program().unwrap();
        interpreter.run(&program).unwrap();
    };
    run(&mut interpreter, ROUNDS);
    run(&mut interpreter, "rounds(50000)");
    let before = resident_kb();
    run(&mut interpreter, "rounds(500000)");
    let after = resident_kb();
    assert!(
        after < before + 8 * 1024,
        "resident memory grew from {before} KB to {after} KB over 500 000 rounds"
    );

    let grid = |rounds: usize| {
        format!(
            "let grid = [[1, 2], [3, 4]]\nlet seen = 0\nlet r = 0\nwhile r < {rounds} {{\n    let label = \"round\"\n    for k in range(2) {{\n        let row = grid[k]\n        seen = seen + row[1 - k] + grid[1 - k][k]\n    }}\n    r = r + 1\n}}"
        )
    };
    run(&mut interpreter, &grid(50_000));
    let before = resident_kb();
    run(&mut interpreter, &grid(500_000));
    let after = resident_kb();
    assert!(
        after < before + 8 * 1024,
        "resident memory grew from {before} KB to {after} KB over 500 000 loops over a list of lists"
    );

    let particles = |rounds: usize| {
        format!(
            "let r = 0\nwhile r < {rounds} {{\n    let label = \"round\"\n    for p in particles {{\n        p.x = p.x + p.vx\n        p.vx = -p.vx\n    }}\n    r = r + 1\n}}"
        )
    };
    run(
        &mut interpreter,
        "struct Particle {\n    x: number,\n    vx: number,\n}\nlet particles = [Particle { x: 1, vx: 2 }, Particle { x: 3, vx: -1 }, Particle { x: 0, vx: 1 }]",
    );
    run(&mut interpreter, &particles(50_000));
    let before = resident_kb();
    run(&mut interpreter, &particles(500_000));
    let after = resident_kb();
    assert!(
        after < before + 8 * 1024,
        "resident memory grew from {before} KB to {after} KB over 500 000 loops over a list of structs"
    );
}
