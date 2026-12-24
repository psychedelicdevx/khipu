use crate::interpreter::Interpreter;
use crate::testing::{boolean, error, number, run_files, run_in, string};
use crate::value::Value;

#[test]
fn a_kernel_that_fails_after_a_list_write_raises_without_writing_twice() {
    let mut interpreter = Interpreter::new();
    run_in(
            &mut interpreter,
            "let xs = [0, 0, 0]\nfn bump(xs: list<number>, at: number) -> number {\n    xs[0] = xs[0] + 1\n    return xs[at]\n}\nfor i in range(100) {\n    bump(xs, 1)\n}\nxs[0] = 0",
        )
        .unwrap();
    let error = run_in(&mut interpreter, "bump(xs, 5)").unwrap_err();
    assert_eq!(error.message, "index 5 is out of range, the length is 3");
    assert_eq!(error.line, 4);
    let error = run_in(&mut interpreter, "bump(xs, 0.5)").unwrap_err();
    assert_eq!(error.message, "index must be a whole number, got 0.5");
    match run_in(&mut interpreter, "xs[0]").unwrap() {
        Some(Value::Number(n)) => assert_eq!(n, 2.0, "the write before the failure ran twice"),
        other => panic!("expected a number, got {other:?}"),
    }
    let error = run_in(
            &mut interpreter,
            "fn fill(xs: list<number>, n: number) -> number {\n    xs[1] = xs[1] + 1\n    let total = 0\n    for i in range(n) {\n        total = total + i\n    }\n    return total\n}\nfor i in range(100) {\n    fill(xs, 1)\n}\nxs[1] = 0\nfill(xs, 1.5)",
        )
        .unwrap_err();
    assert_eq!(error.message, "range needs whole numbers");
    assert_eq!(error.line, 4);
    match run_in(&mut interpreter, "xs[1]").unwrap() {
        Some(Value::Number(n)) => assert_eq!(n, 1.0, "the write before the failure ran twice"),
        other => panic!("expected a number, got {other:?}"),
    }
}

#[test]
fn a_kernel_that_fails_after_a_push_raises_without_pushing_twice() {
    let mut interpreter = Interpreter::new();
    run_in(
            &mut interpreter,
            "let xs = [0]\nfn grow(xs: list<number>, at: number) -> number {\n    push(xs, 7)\n    return xs[at]\n}\nfor i in range(100) {\n    grow(xs, 0)\n}",
        )
        .unwrap();
    let error = run_in(&mut interpreter, "grow(xs, 500)").unwrap_err();
    assert_eq!(
        error.message,
        "index 500 is out of range, the length is 102"
    );
    assert_eq!(error.line, 4);
    match run_in(&mut interpreter, "len(xs)").unwrap() {
        Some(Value::Number(n)) => assert_eq!(n, 102.0, "the push before the failure ran twice"),
        other => panic!("expected a number, got {other:?}"),
    }
    let error = run_in(
            &mut interpreter,
            "let flags = []\nlet seen = 0\nfor i in range(10) {\n    push(flags, i % 2 == 0)\n    if flags[i * 2] {\n        seen = seen + 1\n    }\n}",
        )
        .unwrap_err();
    assert_eq!(error.message, "index 2 is out of range, the length is 2");
    assert_eq!(error.line, 5);
    match run_in(&mut interpreter, "\"${flags} ${seen}\"").unwrap() {
        Some(Value::Str(text)) => assert_eq!(text.as_str(), "[true, false] 1"),
        other => panic!("expected a string, got {other:?}"),
    }
}

#[test]
fn native_code_reads_and_writes_number_and_bool_globals() {
    let program = "let counter = 0\nlet flag = false\nfn bump() {\n    counter = counter + 1\n}\nfn toggle() {\n    flag = !flag\n}\nfn read() -> number {\n    return counter * 2\n}\nlet i = 0\nwhile i < 1000 {\n    bump()\n    toggle()\n    i = i + 1\n}\nlet r = none\nfor k in range(100) {\n    r = bump()\n}\nlet total = 0\nfn add(n: number) {\n    total = total + n\n}\nfor j in range(10) {\n    add(j)\n    total = total + 1\n}\n\"${counter} ${flag} ${read()} ${r} ${total}\"";
    assert_eq!(string(program), "1100 false 2200 none 55");

    let mut interpreter = Interpreter::new();
    run_in(
            &mut interpreter,
            "let count = 0\nlet xs = [1, 2]\nfn step(xs: list<number>, at: number) -> number {\n    count = count + 1\n    return xs[at]\n}\nfn mark(xs: list<number>, at: number) -> number {\n    count = count + 1\n    xs[0] = xs[0] + 1\n    return xs[at]\n}\nfor i in range(100) {\n    step(xs, 0)\n    mark(xs, 1)\n}\ncount = 0",
        )
        .unwrap();
    let error = run_in(&mut interpreter, "step(xs, 7)").unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (5, "index 7 is out of range, the length is 2")
    );
    let error = run_in(&mut interpreter, "mark(xs, 7)").unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (10, "index 7 is out of range, the length is 2")
    );
    match run_in(&mut interpreter, "\"${count} ${xs[0]}\"").unwrap() {
        Some(Value::Str(text)) => assert_eq!(text.as_str(), "2 102"),
        other => panic!("expected a string, got {other:?}"),
    }
}

#[test]
fn records_in_native_code_keep_their_fields_and_their_errors() {
    let program = "fn point(x, y) {\n    return { x: x, y: y }\n}\nfn flagged(n: number) {\n    if n > 2 {\n        return { big: true, n: n }\n    }\n    return { big: false, n: n }\n}\nlet total = 0\nfor i in range(200) {\n    let p = point(i, i + 1)\n    total = total + p.x + p.y * 2\n}\nlet shape = { x: 3, y: 4, name: \"p\" }\nlet area = 0\nlet k = 0\nwhile k < 100 {\n    area = area + shape.x * shape.y\n    k = k + 1\n}\nlet last = point(1, 2)\nfor i in range(100) {\n    last = point(i, 7)\n}\nlet small = flagged(1)\nfor i in range(100) {\n    small = flagged(i % 3)\n}\nlet moved = { x: 1 }\nfor i in range(100) {\n    moved.x = moved.x + 1\n}\n\"${total} ${area} ${last} ${last.x + last.y} ${small} ${flagged(9).big} ${moved}\"";
    assert_eq!(
        string(program),
        "60100 1200 {x: 99, y: 7} 106 {big: false, n: 0} true {x: 101}"
    );
    let missing = error(
        "fn sum(r: record) -> number {\n    let t = 0\n    for i in range(100) {\n        t = t + r.x\n    }\n    return t\n}\nlet fine = sum({ x: 2 })\nsum({ y: 2 })",
    );
    assert_eq!(missing.line, 4);
    assert!(missing.message.contains('x'), "{}", missing.message);
    let changed = "fn sum(r: record) -> number {\n    let t = 0\n    for i in range(100) {\n        if r.on {\n            t = t + 1\n        }\n    }\n    return t\n}\nlet r = { on: true }\nlet first = sum(r)\nr.on = false\n\"${first} ${sum(r)}\"";
    assert_eq!(string(changed), "100 0");
}

#[test]
fn native_code_shares_a_struct_the_way_the_interpreter_does() {
    let program = "struct P {\n    x: number,\n}\nfn f(n: number) -> number {\n    let p = P { x: n }\n    let q = p\n    q.x = 5\n    return p.x\n}\nfn set(p: P) -> number {\n    p.x = 7\n    return p.x\n}\nfn same(p: P) -> P {\n    return p\n}\nlet t = 0\nlet shared = P { x: 0 }\nlet other = shared\nfor i in range(200) {\n    t = t + f(1) + set(shared)\n    other = same(shared)\n}\nother.x = 9\n\"${t} ${shared.x}\"";
    assert_eq!(string(program), "2400 9");
}

#[test]
fn native_loops_grow_and_walk_lists_like_the_interpreter() {
    let program = "let xs = []\nfor i in range(100) {\n    push(xs, i * 2)\n}\nlet flags = []\nfor i in range(10) {\n    push(flags, i % 3 == 0)\n}\nflags[1] = true\nlet total = 0\nfor x in xs {\n    total = total + x\n}\nlet count = 0\nfor flag in flags {\n    if flag {\n        count = count + 1\n    }\n}\nlet live = [1]\nlet steps = 0\nfor x in live {\n    if x < 5 {\n        push(live, x + 1)\n    }\n    steps = steps + 1\n}\n\"${total} ${count} ${flags} ${steps} ${live}\"";
    assert_eq!(
        string(program),
        "9900 5 [true, true, false, true, false, false, true, false, false, true] 5 [1, 2, 3, 4, 5]"
    );
    let redefined = "let push = fn(xs: list<number>, n: number) {\n    print(n)\n}\nlet xs = [0]\nfor i in range(3) {\n    push(xs, i)\n}\nlen(xs)";
    assert_eq!(number(redefined), 1.0);
}

#[test]
fn hot_numeric_functions_run_natively_and_fall_back_when_needed() {
    let program = "fn add(a, b) {\n    return a + b\n}\nfn sum_to(n: number) -> number {\n    let total = 0\n    let i = 0\n    while i <= n {\n        total = add(total, i)\n        i = i + 1\n    }\n    return total\n}\nlet seen = 0\nfor i in range(200) {\n    seen = seen + add(i, 1) + sum_to(10)\n}\n\"${seen} ${add(\"a\", \"b\")} ${sum_to(100000)}\"";
    assert_eq!(string(program), "31100 ab 5000050000");

    let swapped = "fn step(n: number) -> number {\n    return n + 1\n}\nlet total = 0\nfor i in range(100) {\n    total = total + step(i)\n}\nstep = fn(n: number) -> number { return n + 2 }\nfor i in range(100) {\n    total = total + step(i)\n}\ntotal";
    assert_eq!(number(swapped), 5050.0 + 5150.0);

    let deep = error(
        "fn down(n: number) -> number {\n    if n == 0 {\n        return 0\n    }\n    return down(n - 1) + 1\n}\nlet fine = down(5000)\ndown(50000)",
    );
    assert_eq!(
        (deep.line, deep.message.as_str()),
        (5, "too much recursion: more than 10000 calls deep")
    );
}

#[test]
fn hot_loops_run_natively_with_the_same_results() {
    let program = "fn double(n: number) -> number {\n    return n * 2\n}\nlet total = 0\nlet found = false\nlet i = 0\nwhile i < 100000 {\n    i = i + 1\n    if i % 3 == 0 {\n        continue\n    }\n    if i > 90000 && !found {\n        found = true\n    }\n    total = total + double(i) % 7\n    if total > 1000000000 {\n        break\n    }\n}\nlet squares = 0\nfor a in range(1, 300) {\n    for b in range(a) {\n        squares = squares + a * b\n    }\n    a = 0\n}\nlet names = [\"x\"]\nlet seen = 0\nfor name in names {\n    seen = seen + name.len()\n}\nlet mixed = 0\nfor k in range(10) {\n    mixed = mixed + k\n    print(\"\")\n}\n\"${total} ${found} ${i} ${squares} ${seen} ${mixed}\"";
    assert_eq!(string(program), "199999 true 100000 1001283725 1 45");
    let tricky = "fn range(n: number) -> list<number> {\n    return [n, n]\n}\nlet total = 0\nfor x in range(5) {\n    total = total + x\n}\nlet shadow = 1\nlet i = 0\nwhile i < 3 {\n    let shadow = 10\n    total = total + shadow\n    i = i + 1\n}\n\"${total} ${shadow}\"";
    assert_eq!(string(tricky), "40 1");
}

#[test]
fn native_code_keeps_every_rule_of_the_interpreter() {
    let fractional = error(
        "fn total(n) {\n    let t = 0\n    for i in range(n) {\n        t = t + i\n    }\n    return t\n}\nlet fine = total(4)\ntotal(2.5)",
    );
    assert_eq!(
        (fractional.line, fractional.message.as_str()),
        (3, "range needs whole numbers")
    );
    assert_eq!(
        error("let t = 0\nfor i in range(1 / 0) {\n    t = t + 1\n}").message,
        "range needs whole numbers"
    );

    let alias = "fn square(n: number) -> number {\n    return n * n\n}\nlet sq = square\nfn run() -> number {\n    let t = 0\n    for i in range(10) {\n        t = t + sq(i)\n    }\n    return t\n}\nrun()";
    assert_eq!(number(alias), 285.0);

    let shadowed = "fn add(a: number, b: number) -> number {\n    return a + b\n}\nfn fold(add: fn(number, number) -> number, n: number) -> number {\n    let t = 0\n    for i in range(n) {\n        t = add(t, i)\n    }\n    return t\n}\nfold(fn(a: number, b: number) -> number { return a * 2 + b }, 5)";
    assert_eq!(number(shadowed), 26.0);

    let redefined = "fn total(n: number) -> number {\n    let t = 0\n    for i in range(n) {\n        t = t + i\n    }\n    return t\n}\nlet first = total(3)\nlet range = fn(n: number) -> list<number> { return [10, 20] }\n\"${first} ${total(3)}\"";
    assert_eq!(string(redefined), "3 30");

    let twice = string("let r = { a: none, b: none }\nr.a = r\nr.b = r\n\"${r}\"");
    assert_eq!(twice, "{a: ..., b: ...}");
    let chain = "let deep: list = []\nlet other: list = []\nlet a = deep\nlet b = other\nfor _ in range(100) {\n    let inner: list = []\n    push(a, inner)\n    a = inner\n    let next: list = []\n    push(b, next)\n    b = next\n}\ndeep == other";
    assert!(boolean(chain));
    assert_eq!(
            error("let big: list = []\nfor i in range(30) {\n    push(big, i)\n}\npush(big, \"a\")\nbig.sorted()").message,
            "can only sort numbers or strings, got number and string"
        );
    assert_eq!(
        error("\"abc\".repeat(1000000000000)").message,
        "repeat would make a string longer than 1 GB"
    );
}

#[test]
fn hot_list_kernels_keep_the_interpreter_rules() {
    let program = "fn bump(values: list<number>) -> number {\n    values[0] = values[0] + 1\n    return len(values)\n}\nlet xs = [1, 2, 3]\nlet total = 0\nfor n in range(100) {\n    total = total + bump(xs)\n}\n\"${total} ${xs}\"";
    assert_eq!(string(program), "300 [101, 2, 3]");

    let out_of_range = error(
        "fn at(values: list<number>, index: number) -> number {\n    return values[index]\n}\nlet xs = [1, 2]\nlet seen = 0\nfor n in range(70) {\n    seen = seen + at(xs, n % 2)\n}\nat(xs, 5)",
    );
    assert_eq!(
        (out_of_range.line, out_of_range.message.as_str()),
        (2, "index 5 is out of range, the length is 2")
    );

    let shadowed = "fn len(values: list<number>) -> number {\n    return 7\n}\nfn count(values: list<number>) -> number {\n    return len(values)\n}\nlet xs = [1, 2, 3]\nlet total = 0\nfor n in range(70) {\n    total = total + count(xs)\n}\ntotal";
    assert_eq!(number(shadowed), 490.0);
}

#[test]
fn a_top_level_loop_calls_the_current_definition_of_a_function() {
    let program = "fn step(n: number) -> number {\n    return n + 1\n}\nlet total = 0\nfor i in range(100) {\n    total = step(total)\n}\nstep = fn(n: number) -> number {\n    return n + 10\n}\nfor i in range(100) {\n    total = step(total)\n}\ntotal";
    assert_eq!(number(program), 1100.0);
    let deep = error(
        "fn down(n: number) -> number {\n    return down(n + 1)\n}\nlet t = 0\nfor i in range(3) {\n    t = t + down(i)\n}",
    );
    assert_eq!(deep.line, 2);
    assert!(
        deep.message.starts_with("too much recursion"),
        "{}",
        deep.message
    );
}

#[test]
fn native_code_uses_the_globals_of_the_module_that_defined_the_function() {
    let main = "let decoy = 7\nlet second = 9\nimport { bump } from \"counter.kp\"\nlet last = 0\nfor i in range(200) {\n    last = bump()\n}\n\"${last} ${decoy} ${second}\"";
    let result = run_files(
        "module-globals",
        &[
            (
                "counter.kp",
                "let hits = 0\nlet other = 100\nfn bump() -> number {\n    hits = hits + 1\n    other = other - 1\n    return hits\n}\n",
            ),
            ("main.kp", main),
        ],
    );
    match result.unwrap() {
        Some(Value::Str(text)) => assert_eq!(text.as_str(), "200 7 9"),
        other => panic!("expected a string, got {other:?}"),
    }
}

#[test]
fn native_loops_read_lists_of_lists_like_the_interpreter() {
    let program = "let a = [[1, 2, 3], [4, 5, 6]]\nlet b = [[7, 8], [9, 10], [11, 12]]\nlet total = 0\nlet cells = 0\nfor i in range(len(a)) {\n    let row = a[i]\n    for j in range(2) {\n        let sum = 0\n        for k in range(len(row)) {\n            sum = sum + row[k] * b[k][j]\n        }\n        total = total + sum\n    }\n    for x in row {\n        cells = cells + x\n    }\n}\n\"${total} ${cells}\"";
    assert_eq!(string(program), "415 21");

    let mut interpreter = Interpreter::new();
    run_in(
        &mut interpreter,
        "let rows = [[1, 2], [3, 4, 5]]\nlet total = 0",
    )
    .unwrap();
    let error = run_in(
        &mut interpreter,
        "for i in range(2) {\n    for j in range(3) {\n        total = total + rows[i][j]\n    }\n}",
    )
    .unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (3, "index 2 is out of range, the length is 2")
    );
    let error = run_in(
        &mut interpreter,
        "total = 0\nfor i in range(3) {\n    total = total + rows[i][0]\n}",
    )
    .unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (3, "index 2 is out of range, the length is 2")
    );
    let error = run_in(
        &mut interpreter,
        "for i in range(2) {\n    total = total + rows[0][i / 2]\n}",
    )
    .unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (2, "index must be a whole number, got 0.5")
    );
    match run_in(&mut interpreter, "total").unwrap() {
        Some(Value::Number(n)) => assert_eq!(n, 5.0),
        other => panic!("expected a number, got {other:?}"),
    }

    let aliased = "let first = [1]\nlet rows = [first, [2]]\nlet total = 0\nfor i in range(3) {\n    push(first, i)\n    total = total + rows[0][len(first) - 1]\n}\n\"${total} ${len(first)}\"";
    assert_eq!(string(aliased), "3 4");

    let changed = "let grid = [[1, 2], [3, 4]]\nlet sums = 0\nfor round in range(3) {\n    let label = \"r\"\n    grid[1] = [round, round]\n    for k in range(2) {\n        sums = sums + grid[k][k]\n    }\n}\nsums";
    assert_eq!(number(changed), 6.0);

    let mixed =
        "let rows = [[1], [\"a\"]]\nlet t = 0\nfor i in range(1) {\n    t = t + rows[0][0]\n}\nt";
    assert_eq!(number(mixed), 1.0);
}

#[test]
fn native_loops_call_escaping_closures_like_the_interpreter() {
    let counter = "fn counter() {\n    let count = 0\n    return fn() {\n        count = count + 1\n        return count\n    }\n}\n";
    let shape = format!(
        "{counter}let next = counter()\nlet last = 0\nfor i in range(1000) {{\n    last = next()\n}}\n\"${{last}} ${{next()}}\""
    );
    assert_eq!(string(&shape), "1000 1001");

    let swapped = format!(
        "{counter}let a = counter()\nlet b = counter()\nlet pick = a\nlet total = 0\nfor i in range(100) {{\n    if i == 50 {{\n        pick = b\n    }}\n    total = total + pick()\n}}\n\"${{total}} ${{a()}} ${{b()}}\""
    );
    assert_eq!(string(&swapped), "2550 51 51");

    let twins = format!(
        "{counter}let a = counter()\nlet b = counter()\nlet total = 0\nfor i in range(10) {{\n    total = total + a() * 100 + b()\n}}\n\"${{total}} ${{a()}} ${{b()}}\""
    );
    assert_eq!(string(&twins), "5555 11 11");

    let shadowing = format!(
        "{counter}fn next() {{\n    return 1000\n}}\nfn helper() {{\n    return next()\n}}\nfn run() {{\n    let next = counter()\n    let total = 0\n    for i in range(10) {{\n        total = total + next() + helper()\n    }}\n    return total\n}}\nrun()"
    );
    assert_eq!(number(&shadowing), 10055.0);

    let between = format!(
        "{counter}fn doubler() {{\n    let n = 0\n    return fn() {{\n        n = n + 2\n        return n\n    }}\n}}\nlet step = counter()\nlet total = 0\nfor round in range(4) {{\n    let label = \"r\"\n    if round == 1 {{\n        step = counter()\n    }}\n    if round == 2 {{\n        step = doubler()\n    }}\n    for i in range(10) {{\n        total = total + step()\n    }}\n}}\ntotal"
    );
    assert_eq!(number(&between), 530.0);

    let shared = "fn make() {\n    let count = 0\n    return { bump: fn() {\n        count = count + 1\n        return count\n    }, read: fn() {\n        return count * 10\n    } }\n}\nlet m = make()\nlet bump = m.bump\nlet read = m.read\nlet again = bump\nfor i in range(100) {\n    bump()\n}\nlet after = read()\nlet total = 0\nfor i in range(10) {\n    bump()\n    total = total + read()\n}\nfor i in range(10) {\n    bump()\n    again()\n}\n\"${after} ${total} ${read()}\"";
    assert_eq!(string(shared), "1000 10550 1300");

    let redefined = "fn step(n: number) -> number {\n    return n + 1\n}\nfn maker() {\n    let c = 0\n    return fn() {\n        c = step(c)\n        return c\n    }\n}\nlet f = maker()\nlet last = 0\nfor i in range(10) {\n    last = f()\n}\nstep = fn(n: number) -> number {\n    return n + 10\n}\nfor i in range(10) {\n    last = f()\n}\nlast";
    assert_eq!(number(redefined), 110.0);

    let worded = "fn maker() {\n    let name = \"n\"\n    let count = 0\n    return fn() {\n        count = count + len(name)\n        return count\n    }\n}\nlet f = maker()\nlet last = 0\nfor i in range(10) {\n    last = f()\n}\nlast";
    assert_eq!(number(worded), 10.0);

    let mut interpreter = Interpreter::new();
    run_in(
        &mut interpreter,
        "fn maker() {\n    let n = 0\n    return fn(x) {\n        n = n + 1\n        for k in range(x) {\n            n = n + 0\n        }\n        return n\n    }\n}\nlet f = maker()\nlet t = 0",
    )
    .unwrap();
    let error = run_in(
        &mut interpreter,
        "for i in range(10) {\n    t = t + f(i / 4)\n}",
    )
    .unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (5, "range needs whole numbers")
    );
    match run_in(&mut interpreter, "\"${t} ${f(0)}\"").unwrap() {
        Some(Value::Str(text)) => assert_eq!(text.as_str(), "1 3"),
        other => panic!("expected a string, got {other:?}"),
    }
}

#[test]
fn a_loop_is_compiled_once_a_worker_whatever_else_its_tasks_hold() {
    let program = "let out = channel()\nfn count_up_beside(f: any) {\n    let total = 0\n    let i = 0\n    while i < 100 {\n        total = total + i\n        i = i + 1\n    }\n    send(out, total + f([1]))\n}\nfn length(xs: any) -> any {\n    return len(xs)\n}\nfn first(xs: any) -> any {\n    return xs[0]\n}\nfor _ in range(200) {\n    spawn(count_up_beside, length)\n    spawn(count_up_beside, first)\n}\nlet sum = 0\nfor _ in range(400) {\n    sum = sum + receive(out)\n}\nsum";
    assert_eq!(number(program), 400.0 * 4951.0);
    let mut compiled = std::collections::HashMap::new();
    for name in super::COMPILED.lock().unwrap().iter() {
        if name.starts_with("count_up_beside") {
            *compiled.entry(name.clone()).or_insert(0) += 1;
        }
    }
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    assert!(
        (1..=4).contains(&compiled.len()) && compiled.values().all(|times| *times <= workers),
        "compiled {compiled:?} on {workers} workers"
    );
}

#[test]
fn native_loops_run_inside_spawned_tasks_like_the_interpreter() {
    let crunch = "let N = 20000\nlet results = channel()\nfn crunch_in_a_task(seed: number) {\n    let total = 0\n    let i = 0\n    while i < N {\n        total = (total + i * seed) % 1000003\n        i = i + 1\n    }\n    send(results, total)\n}\n";
    let mut expected = 0.0_f64;
    for i in 0..20000 {
        expected = (expected + f64::from(i) * 3.0) % 1000003.0;
    }
    assert_eq!(
        number(&format!(
            "{crunch}spawn(crunch_in_a_task, 3)\nreceive(results)"
        )),
        expected
    );
    assert!(
        crate::native::compiled("crunch_in_a_task"),
        "the loop inside the task ran on the bytecode"
    );
    assert_eq!(
        number(&format!("{crunch}crunch_in_a_task(3)\nreceive(results)")),
        expected
    );

    let structs = "struct P {\n    x: number,\n}\nlet out = channel()\nfn walk(n: number) {\n    let p = P { x: 0 }\n    let xs = []\n    for i in range(n) {\n        p.x = p.x + i\n        push(xs, p.x)\n    }\n    send(out, p.x * 1000 + len(xs))\n}\nspawn(walk, 10)\nreceive(out)";
    assert_eq!(number(structs), 45010.0);

    let eight = "let results = channel()\nfn square(n: number) {\n    let total = 0\n    for i in range(n) {\n        total = total + i * i\n    }\n    send(results, total)\n}\nfor n in range(1, 9) {\n    spawn(square, n * 1000)\n}\nlet sum = 0\nfor _ in range(8) {\n    sum = sum + receive(results)\n}\nsum";
    let mut want = 0.0_f64;
    for n in 1..9 {
        for i in 0..n * 1000 {
            want += f64::from(i * i);
        }
    }
    assert_eq!(number(eight), want);
}

#[test]
fn copies_of_one_loop_woven_together_give_what_each_gives_alone() {
    let program = "let results = channel()\nfn woven_sum(seed: number, turns: number) {\n    let total = 0\n    let i = 0\n    while i < turns {\n        total = (total + i * seed) % 1000003\n        i = i + 1\n    }\n    send(results, [seed, total, i])\n}\nfor seed in range(100) {\n    spawn(woven_sum, seed, seed % 7 * 50000)\n}\nlet seen = [[0]]\nfor _ in range(99) {\n    push(seen, [0])\n}\nfor _ in range(100) {\n    let item = receive(results)\n    seen[item[0]] = item\n}\n\"${seen}\"";
    let mut expected = Vec::new();
    for seed in 0..100 {
        let turns = seed % 7 * 50000;
        let mut total = 0_u64;
        for i in 0..turns {
            total = (total + i * seed) % 1_000_003;
        }
        expected.push(format!("[{seed}, {total}, {turns}]"));
    }
    let expected = format!("[{}]", expected.join(", "));
    let met = (0..50).any(|_| {
        assert_eq!(string(program), expected);
        crate::native::wove("woven_sum", 4)
    });
    assert!(met, "no four tasks met in 50 runs");
}

#[test]
fn a_loop_that_fills_the_core_or_never_waits_on_itself_is_not_woven() {
    let program = "let results = channel()\nfn full_core(seed: number) {\n    let a = 0\n    let b = 0\n    let i = 0\n    while i < 100000 {\n        a = a + i % 7\n        b = b + (i * seed) % 13\n        i = i + 1\n    }\n    send(results, a - a + 1)\n}\nfor seed in range(60) {\n    spawn(full_core, seed)\n}\nlet sum = 0\nfor _ in range(60) {\n    sum = sum + receive(results)\n}\nsum";
    assert_eq!(number(program), 60.0);
    assert!(crate::native::compiled("full_core"));
    assert!(!crate::native::wove("full_core", 1));
}

#[test]
fn a_task_loop_sees_a_callee_rebound_between_spawns() {
    let program = "let out = channel()\nfn step_rebound(n: number) -> number {\n    return n + 1\n}\nfn walk_rebound() {\n    let total = 0\n    for i in range(100) {\n        total = step_rebound(total)\n    }\n    send(out, total)\n}\nspawn(walk_rebound)\nlet first = receive(out)\nstep_rebound = fn(n: number) -> number {\n    return n + 10\n}\nlet seen = 0\nfor _ in range(64) {\n    spawn(walk_rebound)\n}\nfor _ in range(64) {\n    if receive(out) == 1000 {\n        seen = seen + 1\n    }\n}\n\"${first} ${seen}\"";
    assert_eq!(string(program), "100 64");
}

#[test]
fn a_loop_kernel_builds_and_measures_strings_like_the_interpreter() {
    let body = "        let line = \"item ${i}: \" + \"ok\"\n        count = count + len(line)\n        line = \"${i / 4}é${0 - i}|${i * 10000000000000}${0 / 0}\"\n        count = count + len(line)\n        let empty = \"\"\n        count = count + len(empty)\n";
    let native = format!(
        "fn measure_text(n: number) -> number {{\n    let count = 0\n    for i in range(n) {{\n{body}    }}\n    return count\n}}\nmeasure_text(300)"
    );
    let interpreted = format!(
        "let other = \"x\"\nfn measure_bytecode(n: number) -> number {{\n    let count = 0\n    for i in range(n) {{\n        let copy = other\n{body}    }}\n    return count\n}}\nmeasure_bytecode(300)"
    );
    let got = number(&native);
    assert!(
        crate::native::compiled("measure_text"),
        "the string loop ran on the bytecode"
    );
    assert_eq!(got, number(&interpreted));
    assert!(
        !crate::native::compiled("measure_bytecode"),
        "a loop copying a string must stay on the bytecode"
    );

    let escapes = "fn keep_text(n: number) -> string {\n    let last = \"\"\n    for i in range(n) {\n        let line = \"n${i}\"\n        last = line\n    }\n    return last\n}\nkeep_text(300)";
    assert_eq!(string(escapes), "n299");
    assert!(!crate::native::compiled("keep_text"));

    let shown = "let seen = []\nfn show_text(n: number) -> number {\n    let total = 0\n    for i in range(n) {\n        let line = \"${i % 2 == 0}:${i}\"\n        total = total + len(line)\n        if i > n - 3 {\n            push(seen, line)\n        }\n    }\n    return total\n}\n\"${show_text(300)} ${seen}\"";
    assert_eq!(string(shown), "2440 [\"true:298\", \"false:299\"]");
    assert!(!crate::native::compiled("show_text"));

    let error = error(
        "fn whole_text(n: number) -> number {\n    let count = 0\n    for i in range(n) {\n        let line = \"${i}\"\n        count = count + len(line)\n    }\n    return count\n}\nlet fine = whole_text(10)\nwhole_text(2.5)",
    );
    assert_eq!(
        (error.line, error.message.as_str()),
        (3, "range needs whole numbers")
    );
}

#[test]
fn loop_kernel_strings_match_the_interpreter_at_their_edges() {
    let cases = [
        (
            "edges",
            "        let line = \"${(i + 1) / 0}|${0 * -1}|${0 - (i + 1) / 0}\"\n        count = count + len(line)\n",
        ),
        (
            "own_len",
            "        let line = \"abc${i}\"\n        line = \"${len(line)}x${len(line) * 2}\"\n        count = count * 3 + len(line)\n        count = count % 1000003\n",
        ),
        (
            "nested",
            "        let k = 0\n        while k < 3 {\n            let line = \"${k}-${i}\"\n            count = count + len(line)\n            k = k + 1\n        }\n",
        ),
        (
            "shadowed",
            "        let line = \"a\"\n        count = count + len(line)\n        let line = \"${i}bb\"\n        count = count + len(line)\n        let line = \"ccc${i * i}\"\n        count = count + len(line)\n",
        ),
    ];
    for (name, body) in cases {
        let native = format!(
            "fn text_{name}(n: number) -> number {{\n    let count = 0\n    for i in range(n) {{\n{body}    }}\n    return count\n}}\ntext_{name}(300)"
        );
        let interpreted = format!(
            "let other = \"x\"\nfn bytecode_{name}(n: number) -> number {{\n    let count = 0\n    for i in range(n) {{\n        let copy = other\n{body}    }}\n    return count\n}}\nbytecode_{name}(300)"
        );
        let got = number(&native);
        assert!(
            crate::native::compiled(&format!("text_{name}")),
            "{name} ran on the bytecode"
        );
        assert!(!crate::native::compiled(&format!("bytecode_{name}")));
        assert_eq!(got, number(&interpreted), "{name}");
    }

    let faulting = |name: &str, copy: &str| {
        error(&format!(
            "let other = \"x\"\nfn {name}(xs: list<number>, n: number) -> number {{\n    let count = 0\n    for i in range(n) {{\n{copy}        let line = \"item ${{i}}\"\n        line = \"at ${{xs[i + 1000]}}\"\n        count = count + len(line)\n    }}\n    return count\n}}\n{name}([1, 2, 3], 300)"
        ))
    };
    let native = faulting("text_fault", "");
    assert!(crate::native::compiled("text_fault"));
    let interpreted = faulting("bytecode_fault", "        let copy = other\n");
    assert_eq!(
        (native.line, native.message.as_str()),
        (6, "index 1000 is out of range, the length is 3")
    );
    assert_eq!(native.message, interpreted.message);
    assert_eq!(native.line + 1, interpreted.line);
}

const PARTICLES: &str = "struct P {\n    x: number,\n    y: number,\n    vx: number,\n    on: bool,\n}\nstruct Q {\n    x: number,\n    y: number,\n    vx: number,\n    on: bool,\n}\nlet other = \"x\"\nfn make(n: number) {\n    let ps = []\n    for i in range(n) {\n        push(ps, P { x: i, y: i * 2, vx: i % 3 - 1, on: i % 2 == 0 })\n    }\n    return ps\n}\nfn sum(ps) {\n    let t = 0\n    for p in ps {\n        let copy = other\n        t = t + p.x * 3 + p.y * 7 + p.vx\n        if p.on {\n            t = t + 1\n        }\n    }\n    return t\n}\n";

fn struct_loop(name: &str, body: &str, bytecode: bool, list: &str, steps: &str) -> String {
    let mut lines = vec!["    for step in range(n) {".to_string()];
    lines.extend(body.lines().map(str::to_string));
    let mut kept = String::new();
    for line in lines {
        kept.push_str(&line);
        kept.push('\n');
        if bytecode && line.trim_start().starts_with("for ") {
            let indent = line.len() - line.trim_start().len() + 4;
            kept.push_str(&format!("{}let copy = other\n", " ".repeat(indent)));
        }
    }
    format!(
        "{PARTICLES}fn {name}(ps, n) {{\n    let total = 0\n{kept}    }}\n    return total\n}}\nlet ps = {list}\nlet t = {name}(ps, {steps})\n\"${{t}} ${{sum(ps)}} ${{len(ps)}}\""
    )
}

#[test]
fn native_loops_read_and_write_lists_of_structs_like_the_interpreter() {
    let compiled = [
        (
            "walk",
            "        for p in ps {\n            p.x = p.x + p.vx\n            if p.x < 0 || p.x > 20 {\n                p.vx = -p.vx\n            }\n            p.on = !p.on\n            if p.on {\n                total = total + p.x\n            }\n        }\n",
        ),
        (
            "indexed",
            "        for i in range(len(ps)) {\n            ps[i].y = ps[i].y + ps[(i + 1) % len(ps)].x\n            total = total + ps[i].y % 1000\n        }\n",
        ),
    ];
    for (name, body) in compiled {
        let native = struct_loop(&format!("structs_{name}"), body, false, "make(7)", "30");
        let interpreted = struct_loop(&format!("bytecode_{name}"), body, true, "make(7)", "30");
        let got = string(&native);
        assert!(
            crate::native::compiled(&format!("structs_{name}")),
            "{name} ran on the bytecode"
        );
        assert!(!crate::native::compiled(&format!("bytecode_{name}")));
        assert_eq!(got, string(&interpreted), "{name}");
    }

    let refused = [
        (
            "grown",
            "        push(ps, P { x: step, y: 0, vx: 1, on: true })\n        total = total + ps[step].x\n",
            "make(3)",
        ),
        (
            "shrunk",
            "        if len(ps) > 1 {\n            let gone = ps.pop()\n            total = total + gone.x\n        }\n        total = total + ps[0].y\n",
            "make(9)",
        ),
        (
            "handed",
            "        for p in ps {\n            total = total + weigh(p)\n        }\n",
            "make(4)",
        ),
    ];
    let weigh = "fn weigh(p) {\n    return p.x + p.y\n}\n";
    for (name, body, list) in refused {
        let native = format!(
            "{weigh}{}",
            struct_loop(&format!("structs_{name}"), body, false, list, "8")
        );
        let interpreted = format!(
            "{weigh}{}",
            struct_loop(&format!("bytecode_{name}"), body, true, list, "8")
        );
        assert_eq!(string(&native), string(&interpreted), "{name}");
        assert!(
            !crate::native::compiled(&format!("structs_{name}")),
            "{name} must stay on the bytecode"
        );
    }

    let walk = compiled[0].1;
    for (name, list) in [
        (
            "mixed",
            "[P { x: 1, y: 2, vx: 1, on: true }, Q { x: 3, y: 4, vx: -1, on: false }]",
        ),
        (
            "shared",
            "make(2)\nlet one = ps[0]\npush(ps, one)\npush(ps, P { x: 5, y: 5, vx: 1, on: false })",
        ),
    ] {
        let native = struct_loop(&format!("structs_{name}"), walk, false, list, "30");
        let interpreted = struct_loop(&format!("bytecode_{name}"), walk, true, list, "30");
        assert_eq!(string(&native), string(&interpreted), "{name}");
    }
}

#[test]
fn a_list_of_structs_writes_back_through_aliases_and_bools_and_refuses_other_fields() {
    let walk = "        for p in ps {\n            p.x = p.x + p.vx\n            p.on = !p.on\n            total = total + p.x\n        }\n";
    let seen = "\n\"${t} ${one.x} ${one.on} ${ps[0].on} ${sum(ps)}\"";
    let native = struct_loop(
        "structs_alias",
        walk,
        false,
        "make(5)\nlet one = ps[0]",
        "7",
    ) + seen;
    let interpreted = struct_loop(
        "bytecode_alias",
        walk,
        true,
        "make(5)\nlet one = ps[0]",
        "7",
    ) + seen;
    let got = string(&native);
    assert!(crate::native::compiled("structs_alias"));
    assert_eq!(got, string(&interpreted));
    let words: Vec<&str> = got.split(' ').collect();
    assert_eq!(words[1], "-7", "the alias saw the writes: {got}");
    assert_eq!((words[2], words[3]), ("false", "false"), "{got}");

    let shapes = "struct T {\n    x: number,\n    y: number,\n    vx: number,\n    on: bool,\n    tag: string,\n}\nstruct U {\n    x: number,\n    y: number,\n    vx: number,\n    on: bool,\n    at: P,\n}\nstruct M {\n    x: number,\n    y: number?,\n    vx: number,\n    on: bool,\n}\n";
    let fill = "        for p in ps {\n            p.y = p.x + step\n            total = total + p.y\n        }\n";
    for (name, list, native) in [
        ("plain", "make(3)", true),
        (
            "worded",
            "[T { x: 1, y: 2, vx: 1, on: true, tag: \"a\" }, T { x: 2, y: 3, vx: 0, on: false, tag: \"b\" }]",
            false,
        ),
        (
            "nested",
            "[U { x: 1, y: 2, vx: 1, on: true, at: P { x: 0, y: 0, vx: 0, on: false } }]",
            false,
        ),
        (
            "empty",
            "[M { x: 1, y: none, vx: 1, on: true }, M { x: 2, y: 3, vx: 0, on: false }]",
            false,
        ),
    ] {
        let compiled = format!(
            "{shapes}{}",
            struct_loop(&format!("structs_{name}"), fill, false, list, "4")
        );
        let interpreted = format!(
            "{shapes}{}",
            struct_loop(&format!("bytecode_{name}"), fill, true, list, "4")
        );
        assert_eq!(string(&compiled), string(&interpreted), "{name}");
        assert_eq!(
            crate::native::compiled(&format!("structs_{name}")),
            native,
            "{name}"
        );
    }
}

#[test]
fn a_list_of_structs_out_of_range_fails_like_the_interpreter() {
    let far = |name: &str, copy: &str| {
        let mut interpreter = Interpreter::new();
        run_in(
            &mut interpreter,
            &format!(
                "{PARTICLES}fn {name}(ps, n) {{\n    let total = 0\n    for i in range(n) {{\n{copy}        ps[0].x = ps[0].x + 1\n        total = total + ps[i].y\n    }}\n    return total\n}}\nlet ps = make(7)\nlet fine = {name}(ps, 7)"
            ),
        )
        .unwrap();
        let wrote = run_in(&mut interpreter, &format!("{name}(ps, 8)")).unwrap_err();
        let unwritten = run_in(
            &mut interpreter,
            "fn early(ps, n) {\n    let total = 0\n    for i in range(n) {\n        total = total + ps[i + 10].x\n    }\n    return total\n}\nearly(ps, 3)",
        )
        .unwrap_err();
        let after = match run_in(&mut interpreter, "\"${ps[0].x} ${sum(ps)}\"").unwrap() {
            Some(Value::Str(text)) => text.to_string(),
            other => panic!("expected a string, got {other:?}"),
        };
        (wrote, unwritten, after)
    };
    let (native, early, after) = far("structs_far", "");
    let (interpreted, early_bytecode, after_bytecode) =
        far("bytecode_far", "        let copy = other\n");
    assert!(crate::native::compiled("structs_far"));
    assert!(!crate::native::compiled("bytecode_far"));
    assert_eq!(
        (native.line, native.message.as_str()),
        (36, "index 7 is out of range, the length is 7")
    );
    assert_eq!(native.message, interpreted.message);
    assert_eq!(native.line + 1, interpreted.line);
    assert_eq!(
        (early.line, early.message.as_str()),
        (4, "index 10 is out of range, the length is 7")
    );
    assert_eq!(early.message, early_bytecode.message);
    assert_eq!(after, after_bytecode);
    assert!(
        after.starts_with("15 "),
        "ps[0].x went up once a round: {after}"
    );
}

fn both_ways(source: &str) -> (String, String) {
    let mut bytecode = String::new();
    for line in source.lines() {
        bytecode.push_str(line);
        bytecode.push('\n');
        if ["fn ", "for "]
            .iter()
            .any(|start| line.trim_start().starts_with(start))
        {
            bytecode.push_str("if false {\n    print(\"\")\n}\n");
        }
    }
    (string(source), string(&bytecode))
}

#[test]
fn a_struct_field_given_another_kind_stays_on_the_bytecode() {
    let program = "struct P {\n    on: bool,\n    x: number,\n}\nfn made(v) {\n    let p = P { on: v, x: 1 }\n    if p.on {\n        return 1\n    }\n    return 0\n}\nfn written(v) {\n    let p = P { on: false, x: 1 }\n    p.on = v\n    if p.on {\n        return 1\n    }\n    return 0\n}\nlet made_total = 0\nlet written_total = 0\nfor i in range(100) {\n    made_total = made_total + made(true)\n    written_total = written_total + written(true)\n}\n\"${made_total} ${written_total}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "100 100");
    assert_eq!(native, bytecode);
}

#[test]
fn a_list_of_structs_without_fields_stays_on_the_bytecode() {
    let program = "struct E {\n}\nlet es = [E {}, E {}]\nlet n = 0\nfor i in range(3) {\n    n = n + len(es)\n}\nfor e in es {\n    n = n + 1\n}\n\"${n}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "8");
    assert_eq!(native, bytecode);
}

#[test]
fn a_native_loop_keeps_a_variable_apart_from_one_that_shadows_it() {
    let program = "let x = 10\nlet kept = 0\nfn shadowing_loop() {\n    let x = 1\n    for i in range(3) {\n        x = x + 1\n        if i > 0 {\n            let x = x * 100\n            x = x + 1\n            kept = kept + x\n        }\n        for x in range(2) {\n            kept = kept + x\n        }\n        x = x + 1\n    }\n    print(\"\")\n    return x\n}\nlet result = shadowing_loop()\n\"${result} ${x} ${kept}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "7 10 1005");
    assert_eq!(native, bytecode);
    assert!(crate::native::compiled("shadowing_loop"));
}

#[test]
fn functions_that_swapped_names_keep_their_own_kernels() {
    let program = "fn a(x: number) -> number {\n    return x + 1\n}\nfn b(x: number) -> number {\n    return x * 100\n}\nlet t = a\na = b\nb = t\nlet s = 0\nfor i in range(3) {\n    s = s + a(i) + b(i)\n}\n\"${s} ${a(5)} ${b(5)}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "306 500 6");
    assert_eq!(native, bytecode);
}

#[test]
fn a_function_kept_under_an_old_name_calls_the_new_one() {
    let program = "fn fib(n: number) -> number {\n    if n < 2 {\n        return n\n    }\n    return fib(n - 1) + fib(n - 2)\n}\nlet old = fib\nfn other(n: number) -> number {\n    return 100\n}\nfib = other\nlet last = 0\nfor i in range(100) {\n    last = old(5)\n}\n\"${last} ${old(5)}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "200 200");
    assert_eq!(native, bytecode);
}

#[test]
fn a_range_past_exact_whole_numbers_ends_after_as_many_turns() {
    let program = "let xs = [0]\nlet c = 0\nlet sum = 0\nfn far_range(start: number, stop: number) {\n    for i in range(start, stop) {\n        xs[0] = xs[0] + 1\n        c = c + 1\n        sum = sum + i % 1000\n    }\n    print(\"\")\n}\nfar_range(9007199254740992, 9007199254740996)\nfar_range(-9007199254740996, -9007199254740992)\nfar_range(10000000000000000000, 20000000000000000000)\n\"${c} ${xs[0]} ${sum}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "8 8 -4");
    assert_eq!(native, bytecode);
    assert!(crate::native::compiled("far_range"));
}

#[test]
fn a_function_received_twice_calls_what_each_copy_came_with() {
    let program = "fn double(n: number) -> number {\n    return n * 2\n}\nfn triple(n: number) -> number {\n    return n * 3\n}\nlet pick = double\nfn apply_pick(n: number) -> number {\n    return pick(n)\n}\nlet copies = channel()\nsend(copies, apply_pick)\npick = triple\nsend(copies, apply_pick)\nlet a = receive(copies)\nlet b = receive(copies)\nlet last = 0\nfor _ in range(200) {\n    last = a(10)\n}\n\"${last} ${b(10)} ${a(10)}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "20 30 20");
    assert_eq!(native, bytecode);
    assert!(crate::native::compiled("apply_pick"));
}

fn native_and_interpreted(name: &str, before: &str, body: &str, after: &str) -> [String; 2] {
    let answer = |owner: &str, keep: &str| {
        let program = format!(
            "{before}\nfn {owner}(xs, ys, n) {{\n    let total = 0\n    {}\n    return total\n}}\nlet seen = {owner}(xs, ys, 6)\n{after}",
            body.replace("KEEP", keep)
        );
        match crate::testing::run(&program) {
            Ok(Some(Value::Str(text))) => text.to_string(),
            Ok(other) => panic!("expected a string, got {other:?}"),
            Err(error) => format!("{}: {}", error.line, error.message),
        }
    };
    let quick = format!("{name}_quick");
    let slow = format!("{name}_slow");
    let answers = [
        answer(&quick, "total = total + 0"),
        answer(&slow, "let kept = \"${total}\".split(\"\")"),
    ];
    assert!(super::compiled(&quick), "{name} did not compile");
    assert!(
        !super::compiled(&slow),
        "{name} was meant to stay on the bytecode"
    );
    answers
}

#[test]
fn a_second_name_for_a_list_is_the_same_list_in_native_code() {
    let before = "let xs = [1, 2, 3]\nlet ys = [0]";
    let body = "for i in range(n) {\n        KEEP\n        let same = ys\n        push(same, i)\n        same[0] = len(ys)\n        total = total + ys[i] + same[i + 1]\n    }";
    let answers = native_and_interpreted("second_name", before, body, "\"${seen} ${ys}\"");
    assert_eq!(answers[0], "27 [7, 0, 1, 2, 3, 4, 5]");
    assert_eq!(answers[0], answers[1]);
}

#[test]
fn updates_in_native_loops_give_what_the_interpreter_gives() {
    let before = "let xs = [3, 1, 4, 1, 5, 9]\nlet ys = [0, 0, 0]\nfn place(n: number) -> number {\n    return n % 3\n}";
    let body = "for i in range(n) {\n        KEEP\n        ys[place(xs[i])] += 1\n        ys[i % 3] *= 2\n        total += xs[i]\n        total -= 1\n    }";
    let answers = native_and_interpreted("updates", before, body, "\"${seen} ${ys}\"");
    assert_eq!(answers[0], "17 [5, 8, 2]");
    assert_eq!(answers[0], answers[1]);
}

#[test]
fn bit_operations_in_native_loops_give_what_the_interpreter_gives() {
    let before =
        "let xs = [9007199254740991, -9007199254740992, 5, -7, 0, 1]\nlet ys = [3, 0, 53, 1, 2, 4]";
    let body = "let mix = 1\n    for i in range(n) {\n        KEEP\n        mix = (mix ^ (mix << 13)) & 0xffffffff\n        mix ^= mix >> 17\n        mix = (mix ^ (mix << 5)) & 0xffffffff\n        ys[i] = (~xs[i] | ys[i]) ^ (xs[i] >> ys[i])\n        total += mix\n    }";
    let answers = native_and_interpreted("bits", before, body, "\"${seen} ${ys}\"");
    assert_eq!(answers[0], answers[1]);
    for (name, code, message) in [
        (
            "fraction",
            "(xs[i] / 2) & 1",
            "'&' needs whole numbers, got 0.5",
        ),
        (
            "large",
            "~(xs[i] * 9007199254740991)",
            "'~' needs numbers from",
        ),
        (
            "far",
            "1 << (xs[i] * 11)",
            "'<<' shifts by 0 to 53 places, got 55",
        ),
        (
            "back",
            "1 >> -xs[i]",
            "'>>' shifts by 0 to 53 places, got -1",
        ),
        ("wide", "xs[i] << 51", "5 << 51 does not fit"),
        ("order", "0.5 & xs[9]", "index 9 is out of range"),
    ] {
        let before = "let xs = [0, 1, 5, 2, 3, 4]\nlet ys = [0, 0, 0, 0, 0, 0]";
        let body = format!(
            "for i in range(n) {{\n        KEEP\n        ys[i] = 1\n        total = total + ({code})\n    }}"
        );
        let answers = native_and_interpreted(&format!("bits_{name}"), before, &body, "\"\"");
        assert!(answers[0].contains(message), "{name}: {}", answers[0]);
        assert_eq!(answers[0], answers[1]);
    }
}

#[test]
fn conditions_in_native_loops_stop_where_the_interpreter_does() {
    let before = "let xs = [3, 1, 4, 1, 5, 9]\nlet ys = [2, 7, 1, 8, 2, 8]";
    let after = "\"${seen} ${xs}\"";
    for (name, body) in [
        (
            "guarded_and",
            "let i = 0\n    while i < len(xs) && xs[i] < 9 {\n        KEEP\n        total = total + xs[i]\n        i = i + 1\n    }",
        ),
        (
            "guarded_and_to_the_end",
            "let i = 0\n    while i < len(xs) && xs[i] < 10 {\n        KEEP\n        total = total + xs[i]\n        i = i + 1\n    }",
        ),
        (
            "guarded_or",
            "for i in range(9) {\n        KEEP\n        if i >= len(xs) || xs[i] == 1 {\n            total = total + 100\n        } else {\n            total = total + 1\n        }\n    }",
        ),
        (
            "guarded_not",
            "for i in range(9) {\n        KEEP\n        if !(i >= len(xs) || !(xs[i] > 1 && ys[i] < 8)) {\n            total = total + i\n        } else {\n            total = total + 100\n        }\n    }",
        ),
        (
            "nested_choices",
            "for i in range(64) {\n        KEEP\n        let a = i % 2 == 0\n        let b = i % 4 < 2\n        let c = i % 8 < 4\n        if (a || b) && !(b && c) || !a && c {\n            total = total + i * i\n        }\n    }",
        ),
        (
            "not_a_number",
            "let nan = 0 / 0\n    for i in range(4) {\n        KEEP\n        if !(nan < i) && !(nan >= i) {\n            total = total + 1\n        }\n    }",
        ),
    ] {
        let [quick, slow] = native_and_interpreted(name, before, body, after);
        assert_eq!(quick, slow, "{name}");
    }
}

#[test]
fn a_remainder_of_fractions_keeps_every_other_value_of_the_loop() {
    let lines = |from: usize, to: usize, make: &dyn Fn(usize) -> String| {
        (from..to).map(make).collect::<Vec<_>>().join("\n")
    };
    let body = format!(
        "{}\n    for i in range(50) {{\n        KEEP\n{}\n        for j in range(n) {{\n            KEEP\n{}\n            total = total + (i * xs[j]) % 7 + (i * 0.3) % 7\n        }}\n{}\n    }}\n{}",
        lines(0, 8, &|k| format!("    let v{k} = {k}")),
        lines(8, 22, &|k| format!("        let v{k} = {k} - i")),
        lines(0, 22, &|k| format!(
            "            v{k} = v{k} + (i - j * {k}.25) % ({k} + 1.5)"
        )),
        lines(8, 22, &|k| format!(
            "        total = total * 3 % 1000003 + v{k}"
        )),
        lines(0, 8, &|k| format!("    total = total * 3 % 1000003 + v{k}")),
    );
    let before = "let xs = [3, 1, 4, 1, 5, 9]\nlet ys = [2, 7, 1, 8, 2, 8]";
    let [quick, slow] = native_and_interpreted("live_values", before, &body, "\"${seen} ${xs}\"");
    assert_eq!(quick, slow);
}

#[test]
fn a_function_called_from_the_bytecode_gives_the_same_answers_as_native_code() {
    let program = "let level = -0.0\nlet flips = 0\nfn same(x) {\n    return x\n}\nfn under(x: number) -> number {\n    return x + level\n}\nfn flip(on: bool) -> bool {\n    return !on\n}\nfn count() {\n    flips = flips + 1\n}\nfn through(on: bool) -> bool {\n    count()\n    return flip(on)\n}\nlet out = \"\"\nfor i in range(100) {\n    out = \"${1 / same(-0.0)} ${same(0 / 0)} ${1 / under(-0.0)} ${flip(i > 50)} ${through(i < 50)} ${count()}\".lower()\n}\nlevel = 2\n\"${out} ${under(1)} ${flips} ${same(true)} ${same(\"text\")} ${same(7)}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "-inf nan -inf false true none 3 200 true text 7");
    assert_eq!(native, bytecode);
    for name in ["same", "under", "flip", "count", "through"] {
        assert!(crate::native::compiled(name), "{name} was not compiled");
    }
}

#[test]
fn records_and_structs_made_by_native_code_are_like_those_of_the_bytecode() {
    let program = "fn pair(x: number) {\n    return { x: x, big: x > 2 }\n}\nfn made(x: number) -> P {\n    return P { y: x, x: -x }\n}\nstruct P {\n    x: number,\n    y: number,\n}\nlet pairs = []\nlet points = []\nfor i in range(100) {\n    push(pairs, pair(i))\n    push(points, made(i))\n    print(\"\")\n}\npairs[98].x = 7\npoints[98].y = 5\n\"${pairs[97]} ${pairs[98]} ${pairs[99]} ${points[98]} ${points[99]} ${pairs[1] == pair(1)}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(native, bytecode);
    assert!(crate::native::compiled("pair") && crate::native::compiled("made"));

    let mut interpreter = Interpreter::new();
    run_in(
        &mut interpreter,
        "fn single(x: number) {\n    return { x: x }\n}\nlet last = none\nfor i in range(100) {\n    last = single(i)\n    print(\"\")\n}",
    )
    .unwrap();
    let mut shape = || match run_in(&mut interpreter, "single(1)").unwrap() {
        Some(Value::Record(record)) => std::rc::Rc::clone(&record.borrow().shape),
        other => panic!("expected a record, got {other:?}"),
    };
    assert!(std::rc::Rc::ptr_eq(&shape(), &shape()));
}

const HELD: &str = "struct Wind {\n    x: number,\n    on: bool,\n}\nstruct Dot {\n    x: number,\n    y: number,\n}\n";

#[test]
fn a_loop_reads_a_struct_held_in_a_variable() {
    let program = format!(
        "{HELD}fn held_struct(wind, n) {{\n    let total = 0\n    for i in range(n) {{\n        if wind.on {{\n            total = total + wind.x * i\n        }}\n    }}\n    return total\n}}\nlet wind = Wind {{ x: 3, on: true }}\nlet first = held_struct(wind, 100)\nwind.x = 5\nlet second = held_struct(wind, 100)\nwind.on = false\n\"${{first}} ${{second}} ${{held_struct(wind, 100)}}\""
    );
    let (native, bytecode) = both_ways(&program);
    assert_eq!(bytecode, "14850 24750 0");
    assert_eq!(native, bytecode);
    assert!(crate::native::compiled("held_struct"));
}

#[test]
fn a_loop_over_structs_sees_its_writes_through_a_variable_that_shares_one() {
    let program = format!(
        "{HELD}fn blown(dots, by) {{\n    for dot in dots {{\n        dot.x = dot.x + by.x\n    }}\n    return \"${{dots}}\"\n}}\nlet dots = [Dot {{ x: 1, y: 1 }}, Dot {{ x: 2, y: 2 }}]\nlet apart = blown(dots, Dot {{ x: 10, y: 0 }})\nlet shared = blown(dots, dots[0])\n\"${{apart}} ${{shared}}\""
    );
    let (native, bytecode) = both_ways(&program);
    assert_eq!(
        bytecode,
        "[Dot { x: 11, y: 1 }, Dot { x: 12, y: 2 }] [Dot { x: 22, y: 1 }, Dot { x: 34, y: 2 }]"
    );
    assert_eq!(native, bytecode);
    assert!(crate::native::compiled("blown"));
}

#[test]
fn a_loop_leaves_a_struct_in_a_variable_it_writes_or_cannot_flatten_to_the_bytecode() {
    let program = format!(
        "{HELD}struct Named {{\n    x: number,\n    name: string,\n}}\nfn written_struct(dot, n) {{\n    for i in range(n) {{\n        dot.x = dot.x + i\n    }}\n    return dot.x\n}}\nfn named_struct(named, n) {{\n    let total = 0\n    for i in range(n) {{\n        total = total + named.x\n    }}\n    return total\n}}\nfn swapped_struct(dot, n) {{\n    let total = 0\n    for i in range(n) {{\n        total = total + dot.x\n    }}\n    return total\n}}\nlet dot = Dot {{ x: 1, y: 2 }}\nlet w = written_struct(dot, 10)\nlet m = named_struct(Named {{ x: 2, name: \"a\" }}, 10)\nlet s = swapped_struct(dot, 10) + swapped_struct(Wind {{ x: 1, on: true }}, 10) + swapped_struct({{ y: 1, x: 7 }}, 10)\n\"${{w}} ${{dot.x}} ${{m}} ${{s}}\""
    );
    let (native, bytecode) = both_ways(&program);
    assert_eq!(bytecode, "46 46 20 540");
    assert_eq!(native, bytecode);
    assert!(!crate::native::compiled("written_struct"));
    assert!(!crate::native::compiled("named_struct"));
    assert!(crate::native::compiled("swapped_struct"));
}

fn left_behind(setup: &str, program: &str, shown: &str) -> (Option<(usize, String)>, String) {
    let mut interpreter = Interpreter::new();
    run_in(&mut interpreter, setup).unwrap();
    let failure = run_in(&mut interpreter, program)
        .err()
        .map(|error| (error.line, error.message));
    match run_in(&mut interpreter, shown).unwrap() {
        Some(Value::Str(text)) => (failure, text.to_string()),
        other => panic!("expected a string, got {other:?}"),
    }
}

#[test]
fn a_loop_that_checks_its_bounds_once_stops_where_the_bytecode_does() {
    let setup = "struct P {\n    x: number,\n}\nlet xs = [1, 2, 3, 4]\nlet ys = [5, 6, 7]\nlet on = [true, false, true, true]\nlet rows = [[1, 2], [3], [4, 5]]\nlet ps = [P { x: 1 }, P { x: 2 }, P { x: 3 }]\nlet turns = 0\nlet t = 0";
    let shown = "\"${xs} ${ys} ${on} ${rows} ${ps} ${turns} ${t}\"";
    let ranges = [
        "4",
        "5",
        "-2, 0",
        "2, 4",
        "2, 9",
        "3, 1",
        "-0, 3",
        "0.5, 3",
        "1, 2.5",
        "0 / 0",
        "0, 1 / 0",
        "0, 10000000000000000000000",
        "len(xs)",
        "len(ys)",
    ];
    let bodies = [
        "t = t + xs[i]",
        "ys[i] = ys[i] + xs[i]",
        "xs[i] = xs[i] + 1\n    t = t + ys[i]",
        "t = t + rows[i][0]\n    ys[0] = t",
        "ps[i].x = ps[i].x + xs[i]",
        "on[i] = !on[i]\n    t = t + ys[2 - i]",
        "if i < len(ys) {\n        t = t + ys[i]\n    }",
        "if turns > 2 {\n        break\n    }\n    t = t + xs[i]",
        "push(ys, xs[i])\n    t = t + ys[i]",
        "t = t + xs[i]\n    i = i + 2\n    t = t + xs[i]",
        "xs[0] = 9\n    for j in range(i) {\n        t = t + xs[j] * ys[i]\n    }",
        "ys[i] = xs[i + 1]",
        "t = t + xs[i - 1] * ys[i - 0]",
        "xs[0] = xs[0] + 1\n    while i < len(ys) {\n        t = t + ys[i] * xs[i + 1]\n        i = i + 1\n    }",
    ];
    for range in ranges {
        for body in bodies {
            let program = |guard: &str| {
                format!(
                    "for i in range({range}) {{{guard}\n    turns = turns + 1\n    if turns > 9 {{\n        break\n    }}\n    {body}\n}}"
                )
            };
            let native = left_behind(setup, &program(""), shown);
            let bytecode = left_behind(setup, &program(" if false { print(\"\") }"), shown);
            assert_eq!(native, bytecode, "{range}: {body}");
        }
    }
}

#[test]
fn a_while_loop_that_checks_its_bounds_once_stops_where_the_bytecode_does() {
    let setup = "let xs = [1, 2, 3, 4]\nlet ys = [5, 6, 7]\nlet turns = 0\nlet t = 0\nlet i = 0";
    let shown = "\"${xs} ${ys} ${turns} ${t} ${i}\"";
    let starts = ["0", "2", "-1", "0.5", "0 / 0"];
    let conditions = [
        "i < len(xs)",
        "i <= len(ys)",
        "i < 2.0000000000000004",
        "i <= 3.5",
        "i < 9 && t < 40",
        "i < 10000000000000000000000",
    ];
    let steps = ["1", "2", "0", "0.5", "-1", "1 / 0", "turns"];
    let bodies = [
        "ys[i] = ys[i] + xs[i]",
        "xs[i] = t\n    t = t + xs[i + 2]",
        "xs[i] = t\n    t = t + xs[i - 1]",
        "if turns == 2 {\n        continue\n    }\n    t = t + ys[i]",
    ];
    for start in starts {
        for condition in conditions {
            let at = (start.len() + condition.len()) % steps.len();
            for (step, body) in bodies
                .iter()
                .enumerate()
                .flat_map(|(nth, body)| [("1", body), (steps[(at + nth) % steps.len()], body)])
            {
                let program = |guard: &str| {
                    format!(
                        "i = {start}\nwhile {condition} {{{guard}\n    turns = turns + 1\n    if turns > 9 {{\n        break\n    }}\n    {body}\n    i = i + {step}\n}}"
                    )
                };
                let native = left_behind(setup, &program(""), shown);
                let bytecode = left_behind(setup, &program(" if false { print(\"\") }"), shown);
                assert_eq!(native, bytecode, "{start}, {condition}, {step}: {body}");
            }
        }
    }
}

#[test]
fn a_loop_compiles_when_a_function_has_a_variable_of_the_same_name() {
    let program = "fn own_names(n) {\n    let twice = fn(total: number) {\n        let i = total * 2\n        for step in range(1) {\n            i = i + step\n        }\n        return i\n    }\n    let total = 0\n    for step in range(n) {\n        let i = step + 1\n        total = total + i\n    }\n    return twice(total)\n}\nlet sum = own_names(10)\nif sum > 0 {\n    let i = 0\n    while i < 10 {\n        sum = sum + i\n        i = i + 1\n    }\n}\n\"${sum}\"";
    let (native, bytecode) = both_ways(program);
    assert_eq!(bytecode, "155");
    assert_eq!(native, bytecode);
    assert!(crate::native::compiled("own_names"));
}

#[test]
fn a_name_an_inner_function_uses_before_or_outside_its_own_is_still_captured() {
    for (body, expected) in [
        (
            "let f = fn() {\n    x = x + 1\n    let x = 50\n    x = x + 1\n}\nf()\nf()",
            "3",
        ),
        (
            "let f = fn() {\n    let x = x + 1\n    return x\n}\nx = f() + f()",
            "4",
        ),
        (
            "let f = fn() {\n    if true {\n        let x = 9\n    }\n    x = x + 4\n}\nf()",
            "5",
        ),
        (
            "let f = fn() {\n    for x in range(x + 2) {\n        x = 7\n    }\n    x = x + 1\n}\nf()",
            "2",
        ),
        (
            "let f = fn(y) {\n    match y {\n        1 => { x = 20 }\n        x => { x = 30 }\n    }\n}\nf(2)\nf(1)",
            "20",
        ),
        (
            "let f = fn(x) {\n    return fn() {\n        x = x + 1\n        return x\n    }\n}\nlet g = f(5)\ng()\nx = x + g()",
            "8",
        ),
        (
            "let f = fn() {\n    let g = fn() {\n        x = x + 10\n    }\n    g()\n    let x = 3\n}\nf()",
            "11",
        ),
        (
            "let f = fn(n) {\n    if n == 0 {\n        return x\n    }\n    return f(n - 1) + 1\n}\nx = f(5)",
            "6",
        ),
    ] {
        let inner: String = body.lines().map(|line| format!("    {line}\n")).collect();
        let program =
            format!("fn holds() {{\n    let x = 1\n{inner}    return x\n}}\n\"${{holds()}}\"");
        assert_eq!(string(&program), expected, "{body}");
        assert_eq!(
            string(&format!("let x = 1\n{body}\n\"${{x}}\"")),
            expected,
            "{body}"
        );
        assert_eq!(
            string(&format!(
                "let out = 0\nif true {{\n    let x = 1\n{inner}    out = x\n}}\n\"${{out}}\""
            )),
            expected,
            "{body}"
        );
    }
}

#[test]
fn a_function_called_in_a_loop_may_change_its_limit_its_variable_or_its_list() {
    let globals = "let limit = 3\nlet at = 0\nfn widen() {\n    limit = limit + 1\n    return 1\n}\nfn skip() {\n    at = at + 2\n    return 1\n}\nfn put(zs: list<number>, place: number) -> number {\n    zs[place] = 9\n    return 1\n}\nfn grow(zs: list<number>) {\n    push(zs, 1)\n    return 1\n}";
    for (name, native_code, body, expected) in [
        (
            "widened",
            true,
            "let i = 0\n    while i < limit {\n        t = t + xs[i] * widen()\n        i = i + 1\n    }",
            "index 5 is out of range, the length is 5",
        ),
        (
            "skipped",
            true,
            "at = 0\n    while at < len(xs) {\n        t = t + skip()\n        t = t + xs[at]\n        at = at + 1\n    }",
            "index 5 is out of range, the length is 5",
        ),
        (
            "written",
            true,
            "for i in range(len(xs)) {\n        t = t + put(xs, 4 - i)\n        t = t + xs[i]\n    }",
            "35 [9, 9, 9, 9, 9]",
        ),
        (
            "grown",
            false,
            "for i in range(8) {\n        t = t + grow(xs)\n        t = t + xs[i]\n    }",
            "26 [1, 2, 3, 4, 5, 1, 1, 1, 1, 1, 1, 1, 1]",
        ),
    ] {
        let program = |owner: &str, guard: &str| {
            format!(
                "{globals}\nlet xs = [1, 2, 3, 4, 5]\nfn {owner}(xs: list<number>) -> number {{\n    let t = 0\n    {}\n    return t\n}}\nlet t = {owner}(xs)\n\"${{t}} ${{xs}}\"",
                body.replacen(" {\n", &format!(" {{{guard}\n"), 1)
            )
        };
        let answer = |program: &str| match crate::testing::run(program) {
            Ok(Some(Value::Str(text))) => text.to_string(),
            Ok(other) => panic!("expected a string, got {other:?}"),
            Err(error) => error.message,
        };
        let native = answer(&program(name, ""));
        let bytecode = answer(&program(
            &format!("{name}_slow"),
            " if false { print(\"\") }",
        ));
        assert_eq!(native, bytecode, "{name}");
        assert_eq!(bytecode, expected, "{name}");
        assert_eq!(crate::native::compiled(name), native_code, "{name}");
    }
}

fn contract_both_ways(name: &str, program: &str) -> String {
    let answer = |owner: &str, keep: &str| {
        let source = program.replace("OWNER", owner).replace("KEEP", keep);
        match crate::testing::run(&source) {
            Ok(Some(value)) => value.to_string(),
            Ok(None) => String::new(),
            Err(error) => format!("{error:?}").replace(owner, "OWNER"),
        }
    };
    let native = answer(&format!("contract_{name}"), "");
    let bytecode = answer(&format!("bytecode_{name}"), "if false { print(\"\") }");
    assert!(!super::compiled(&format!("bytecode_{name}")), "{name}");
    assert_eq!(native, bytecode, "{name}");
    native
}

const CAPPED: &str = "fn capped(value: number, most: number) -> number\n    requires most >= 0\n    ensures result < 90\n{ KEEP\n    if value > most {\n        return most\n    }\n    return value\n}\n";

#[test]
fn a_contract_is_checked_in_native_code_and_worded_by_the_bytecode() {
    let cases = [
        ("holds", "capped(i % 50, 40)", 300, "7080"),
        (
            "requires",
            "capped(i % 50, 250 - i)",
            300,
            "capped requires most >= 0 (value = 1, most = -1)",
        ),
        (
            "ensures",
            "capped(i, 400)",
            300,
            "capped ensures result < 90, but it returned 90",
        ),
        (
            "at_once",
            "capped(i, 0 - 1)",
            300,
            "capped requires most >= 0 (value = 0, most = -1)",
        ),
    ];
    for (name, call, rounds, want) in cases {
        let answer = contract_both_ways(
            name,
            &format!(
                "{CAPPED}fn OWNER(n: number) -> number {{\n    let total = 0\n    for i in range(n) {{ KEEP\n        total = total + {call}\n    }}\n    print(\"\")\n    return total\n}}\nOWNER({rounds})"
            ),
        );
        assert!(answer.contains(want), "{name}: {answer}");
        assert!(super::compiled(&format!("contract_{name}")), "{name}");
    }
}

#[test]
fn contracts_of_every_shape_compile() {
    let cases = [
        (
            "recursion",
            "fn OWNER(n)\n    requires n != 3\n    ensures result >= 0\n{ KEEP\n    if n < 1 {\n        return 0\n    }\n    return OWNER(n - 2) + 1\n}\nlet t = 0\nfor i in range(100) { KEEP\n    t = t + OWNER(i * 2)\n}\nprint(t)\nOWNER(41)",
            "OWNER requires n != 3 (n = 3)",
        ),
        (
            "helper",
            "fn small(x: number) -> bool { KEEP\n    return x < 200\n}\nfn OWNER(x: number) -> number\n    requires small(x)\n{ KEEP\n    return x\n}\nlet t = 0\nfor i in range(300) { KEEP\n    t = t + OWNER(i)\n}",
            "OWNER requires small(x) (x = 200)",
        ),
        (
            "written_after",
            "fn OWNER(xs: list<number>, at: number) -> number\n    requires at < 2\n{ KEEP\n    xs[at] = xs[at] + 1\n    return xs[at]\n}\nlet xs = [0, 0]\nfor i in range(300) { KEEP\n    OWNER(xs, i % 2)\n}\nOWNER(xs, 2)",
            "OWNER requires at < 2 (xs = [150, 150], at = 2)",
        ),
        (
            "global",
            "let calls = 0\nfn OWNER(x: number) -> number\n    ensures calls < 250\n{ KEEP\n    calls = calls + 1\n    return x\n}\nfor i in range(300) { KEEP\n    OWNER(i)\n}",
            "OWNER ensures calls < 250, but it returned 249",
        ),
    ];
    for (name, program, want) in cases {
        let answer = contract_both_ways(name, program);
        assert!(answer.contains(want), "{name}: {answer}");
        assert!(super::compiled(&format!("contract_{name}")), "{name}");
    }
}

#[test]
fn a_contract_that_could_fail_after_a_write_to_a_list_stays_on_the_bytecode() {
    let cases = [
        (
            "ensures_after",
            "let xs = [0]\nfn OWNER(at: number, xs: list<number>) -> number\n    ensures result < 250\n{ KEEP\n    xs[0] = xs[0] + 1\n    return xs[0]\n}\nfor i in range(300) { KEEP\n    OWNER(i, xs)\n}",
            "OWNER ensures result < 250, but it returned 250",
        ),
        (
            "earlier_turn",
            "fn low(x: number) -> number\n    requires x < 250\n{ KEEP\n    return x\n}\nlet xs = [0]\nfn OWNER() { KEEP\n    for i in range(300) { KEEP\n        xs[0] = xs[0] + low(i)\n    }\n}\nOWNER()",
            "low requires x < 250 (x = 250)",
        ),
        (
            "earlier_call",
            "fn low(x: number) -> number\n    requires x < 250\n{ KEEP\n    return x\n}\nfn OWNER(xs: list<number>, x: number) -> number { KEEP\n    xs[0] = x\n    return low(x)\n}\nlet xs = [0]\nfor i in range(300) { KEEP\n    OWNER(xs, i)\n}",
            "low requires x < 250 (x = 250)",
        ),
    ];
    for (name, program, want) in cases {
        let answer = contract_both_ways(name, program);
        assert!(answer.contains(want), "{name}: {answer}");
        assert!(!super::compiled(&format!("contract_{name}")), "{name}");
    }
}

#[test]
fn a_small_function_put_inline_counts_as_a_call() {
    for depth in 9_994..=10_000 {
        let program = format!(
            "fn one(n: number) -> number {{\n    return n + 1\n}}\nfn two(n: number) -> number {{\n    return one(n) * 2\n}}\nfn inline_depth(n: number) -> number {{\n    if n < 1 {{\n        return two(n)\n    }}\n    return inline_depth(n - 1) + 1\n}}\nfor i in range(300) {{\n    inline_depth(i % 3)\n}}\ninline_depth({depth})"
        );
        let native = crate::testing::run(&program);
        let wanted = (depth <= 9_997).then(|| f64::from(depth) + 2.0);
        assert_eq!(
            native.ok().map(|value| value.unwrap().to_string()),
            wanted.map(|n| n.to_string())
        );
    }
    assert!(super::compiled("inline_depth"));
}

#[test]
fn a_loop_leaves_the_globals_of_an_inline_function_as_the_bytecode_does() {
    let setup = "let xs = [0, 0, 0]\nlet calls = 0\nlet even = true\nfn note(xs: list<number>, at: number) -> number { KEEP\n    calls = calls + 1\n    even = !even\n    xs[0] = xs[0] + at\n    return xs[at % 7]\n}\nfn warm(xs: list<number>) -> number { KEEP\n    let sum = 0\n    for i in range(300) { KEEP\n        sum = sum + note(xs, i % 3 * 7)\n    }\n    return sum\n}\nwarm(xs)";
    let program = "let sum = 0\nfor i in range(300) { KEEP\n    sum = sum + note(xs, i % 7)\n}";
    let shown = "\"${xs} ${calls} ${even}\"";
    let [native, bytecode] = ["", "if false { print(\"\") }"].map(|keep| {
        left_behind(
            &setup.replace("KEEP", keep),
            &program.replace("KEEP", keep),
            shown,
        )
    });
    assert_eq!(native, bytecode);
    let (line, message) = native.0.expect("an index out of range");
    assert_eq!(
        (line, message.as_str()),
        (8, "index 3 is out of range, the length is 3")
    );
    assert!(native.1.ends_with(" 304 true"), "{}", native.1);
}
