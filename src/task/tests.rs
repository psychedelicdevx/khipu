use std::collections::VecDeque;

use crate::testing::{boolean, error, error_within, number, string};
use crate::value::Value;

#[test]
fn select_reports_a_missing_list_exactly() {
    assert_eq!(
        super::select(&[Value::Number(1.0)]).unwrap_err(),
        "select needs a list of channels"
    );
}

#[test]
fn close_reports_each_wrong_argument_in_the_voice() {
    let channel = super::channel(&[]).unwrap();
    assert_eq!(
        super::close(&[]).unwrap_err(),
        "close expects a channel, or a websocket and an optional code and reason"
    );
    assert_eq!(
        super::close(&[Value::Number(1.0)]).unwrap_err(),
        "close needs a channel or a websocket, got number"
    );
    assert_eq!(
        super::close(&[channel.clone(), Value::str("x")]).unwrap_err(),
        "a close code must be a number, got string"
    );
    assert_eq!(
        super::close(&[channel.clone(), Value::Number(1000.0), Value::Number(1.0)]).unwrap_err(),
        "a close reason must be a string, got number"
    );
}

#[test]
fn a_closed_channel_drains_then_gives_none() {
    assert_eq!(
        string(
            "let c = channel()\nsend(c, 1)\nsend(c, 2)\nclose(c)\nclose(c)\n\"${receive(c)} ${receive(c)} ${receive(c)} ${receive(c)}\""
        ),
        "1 2 none none"
    );
    let workers = "let jobs = channel()\nlet done = channel()\nfn worker() {\n    let total = 0\n    let item = receive(jobs)\n    while item != none {\n        total = total + item\n        item = receive(jobs)\n    }\n    send(done, total)\n}\nspawn(worker)\nspawn(worker)\nfor n in range(1, 11) {\n    send(jobs, n)\n}\nclose(jobs)\nreceive(done) + receive(done)";
    assert_eq!(number(workers), 55.0);
    let picked = "let open = channel()\nlet shut = channel()\nclose(shut)\nlet got = 0\nselect {\n    x = receive(open) => got = 1\n    y = receive(shut) => got = y ?? 2\n}\ngot";
    assert_eq!(number(picked), 2.0);
    let late = error("let c = channel()\nclose(c)\n\nsend(c, 1)");
    assert_eq!(
        (late.line, late.message.as_str()),
        (4, "cannot send on a closed channel")
    );
    let stuck = error_within(
        "let jobs = channel()\nfn worker() {\n    while receive(jobs) != none {\n    }\n}\nspawn(worker)\nclose(jobs)\nreceive(jobs)\nreceive(jobs)\nreceive(channel())",
        30,
    );
    assert_eq!(
        (stuck.line, stuck.message.as_str()),
        (
            10,
            "deadlock: every task is waiting on a channel that will never get a value"
        )
    );
}
#[test]
fn runs_tasks_that_talk_over_channels() {
    let workers = "let done = channel()\nfn square(n: number) {\n    send(done, n * n)\n}\nfor n in range(1, 11) {\n    spawn(square, n)\n}\nlet total = 0\nfor _ in range(10) {\n    total = total + receive(done)\n}\ntotal";
    assert_eq!(number(workers), 385.0);

    let copies = "let box = channel()\nlet items: list = [1, 2]\npush(items, items)\nsend(box, items)\nlet got = receive(box)\npush(got, 3)\nlen(items) * 10 + len(got[2])";
    assert_eq!(number(copies), 34.0);

    let shapes = "struct P {\n    x: number,\n\n    fn double(self) -> number {\n        return self.x * 2\n    }\n}\nenum S {\n    A(number),\n}\nlet back = channel()\nfn echo(p: P, s: S) {\n    send(back, [p, s])\n}\nspawn(echo, P { x: 4 }, S.A(1))\nlet got = receive(back)\ngot[0].double() == 8 && got[1] == S.A(1) && got[0] == P { x: 4 }";
    assert!(boolean(shapes));

    let closures = "let back = channel()\nlet base = 5\nfn countdown(n: number) -> number {\n    if n == 0 {\n        return base\n    }\n    return countdown(n - 1) + 1\n}\nfn run(f: fn(number) -> number) {\n    send(back, f(3))\n}\nspawn(run, countdown)\nreceive(back)";
    assert_eq!(number(closures), 8.0);

    let picks = "let a = channel()\nlet b = channel()\nsend(b, 7)\nlet got = 0\nselect {\n    x = receive(a) => {\n        got = x\n    }\n    y = receive(b) => {\n        got = y * 2\n    }\n}\ngot";
    assert_eq!(number(picks), 14.0);

    let stuck = error_within(
        "let nobody = channel()\nfn wait() {\n    receive(channel())\n}\nspawn(wait)\nreceive(nobody)",
        30,
    );
    assert_eq!(stuck.line, 6);
    assert_eq!(
        stuck.message,
        "deadlock: every task is waiting on a channel that will never get a value"
    );
    assert_eq!(
        error("select {}").message,
        "select needs at least one receive(channel) arm"
    );
    assert_eq!(
        error("send(1, 2)").message,
        "argument 1 of 'send' should be channel, got number"
    );
    let built_in = error("let x = 1\nspawn(print, \"x\")");
    assert_eq!(
        (built_in.line, built_in.message.as_str()),
        (
            2,
            "spawn needs a function written in Khipu, got the built-in 'print'"
        )
    );
    let runtime_send = error("fn f(x) {\n    send(x, 1)\n}\nf(1)");
    assert_eq!(
        (runtime_send.line, runtime_send.message.as_str()),
        (2, "send needs a channel, got number")
    );
    let runtime_select =
        error("fn f(x) {\n    select {\n        v = receive(x) => print(v)\n    }\n}\nf(1)");
    assert_eq!(
        (runtime_select.line, runtime_select.message.as_str()),
        (2, "select can only receive from a channel, got number")
    );
}

#[test]
fn a_wait_ends_once_and_a_late_message_wakes_the_next_waiter() {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    let Value::Channel(channel) = super::channel(&[]).unwrap() else {
        panic!("expected a channel");
    };
    let program = super::program();
    let waits = [(); 2].map(|()| {
        let wait = super::lock(&program.world).begin(true);
        let none = super::take_or_wait(&[Arc::clone(&channel)], &wait, None, 1, &program);
        assert!(none.is_none());
        wait
    });
    assert!(super::lock(&program.world).end(&waits[0]));
    assert!(!super::lock(&program.world).end(&waits[0]));
    assert_eq!(super::lock(&program.world).blocked, 1);

    super::send(&[Value::Channel(channel), Value::Number(1.0)]).unwrap();
    assert!(waits[1].over.load(Ordering::Acquire));
    assert_eq!(super::lock(&program.world).blocked, 0);
}

#[test]
fn a_task_waiting_on_a_channel_is_named_when_the_program_ends() {
    let program =
        "fn waiter() {\n    receive(channel())\n}\nfn done() {\n}\nspawn(waiter)\nspawn(done)";
    crate::testing::run(program).unwrap();
    assert_eq!(
        super::unfinished(std::time::Duration::from_secs(10)),
        super::Unfinished {
            waiting: vec![std::sync::Arc::from("waiter")],
            running: vec![],
        }
    );
}

#[test]
fn a_task_still_working_when_the_program_ends_is_named() {
    let program = "fn work() {\n    let i = 0\n    while i < 300000000 {\n        i = i + 1\n    }\n}\nspawn(work)";
    crate::testing::run(program).unwrap();
    assert_eq!(
        super::unfinished(std::time::Duration::from_millis(1)),
        super::Unfinished {
            waiting: vec![],
            running: vec![std::sync::Arc::from("work")],
        }
    );
}

#[test]
fn a_test_waits_as_long_as_its_tasks_go_on_ending() {
    use std::time::Duration;
    let left = |test| {
        let program = super::program();
        super::lock(&program.world).names = (0..5).map(|task| (task, "work".into())).collect();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for task in 0..5 {
                    std::thread::sleep(Duration::from_millis(300));
                    super::lock(&program.world).names.remove(&task);
                    program.wake.notify_all();
                }
            });
            super::unfinished_since(0, Duration::from_secs(1), test)
                .running
                .len()
        })
    };
    assert_eq!(left(true), 0);
    assert_ne!(left(false), 0);
}

#[test]
fn a_task_listening_to_the_outside_is_not_named_when_the_program_ends() {
    struct Silent;
    impl super::Endpoint for Silent {
        fn send(&self, _: &crate::value::Value) -> Result<bool, String> {
            Ok(true)
        }
        fn close(&self, _: u16, _: &str) {}
        fn protocol(&self) -> Option<String> {
            None
        }
    }
    let program = "fn listen(c: channel) {\n    receive(c)\n}\nlisten";
    let listen = crate::testing::run(program).unwrap().unwrap();
    let outside = super::endpoint(|_| std::sync::Arc::new(Silent));
    super::spawn(&[listen, crate::value::Value::Channel(outside)]).unwrap();
    assert_eq!(
        super::unfinished(std::time::Duration::from_secs(10)),
        super::Unfinished::default()
    );
}

#[test]
fn a_call_that_ends_a_time_slice_runs_once() {
    let calls = |setup: &str, call: &str| {
        string(&format!(
            "{setup}\nfn work(out: channel) {{\n    let i = 0\n    while i < 20000 {{\n        {call}\n        {call}\n        let got = {call}\n        if got != i {{\n            send(out, \"${{i}} gave ${{got}}\")\n            return\n        }}\n        i = i + 1\n    }}\n    send(out, \"${{i}}\")\n}}\nlet out = channel()\nspawn(work, out)\nreceive(out)"
        ))
    };
    let same = "fn same(n: number) -> number {\n    return n\n}";
    let method = "struct Same {\n    f: fn(number) -> number,\n\n    fn of(self, n: number) -> number {\n        return n\n    }\n}";
    assert_eq!(calls(same, "same(i)"), "20000");
    assert_eq!(calls(same, "same(i + 0)"), "20000");
    assert_eq!(calls("", "Math.floor(i)"), "20000");
    assert_eq!(
        calls("", "{ f: fn(n: number) -> number { return n } }.f(i)"),
        "20000"
    );
    assert_eq!(calls(method, "Same { f: Math.floor }.of(i)"), "20000");
    assert_eq!(calls(method, "Same { f: Math.floor }.f(i)"), "20000");
}

#[test]
fn a_blocking_function_in_a_field_can_wait() {
    assert_eq!(
        number(
            "fn work(inbox: channel, out: channel) {\n    let tools = { get: receive }\n    send(out, 0)\n    send(out, tools.get(inbox))\n}\nlet inbox = channel()\nlet out = channel()\nspawn(work, inbox, out)\nreceive(out)\nlet i = 0\nlet text = \"\"\nwhile i < 200000 {\n    text = \"${i}\"\n    i = i + 1\n}\nsend(inbox, 7)\nreceive(out)"
        ),
        7.0
    );
}

fn globals_of(program: &str) -> Vec<Vec<String>> {
    let value = crate::testing::run(program).unwrap().unwrap();
    let graph = super::pack(&[value]);
    let mut taken: Vec<Vec<String>> = graph
        .nodes
        .iter()
        .filter_map(|node| match node {
            super::Node::Globals(names, values) => {
                let mut taken: Vec<String> = values
                    .iter()
                    .map(|(slot, _)| names[*slot as usize].clone())
                    .collect();
                taken.sort();
                Some(taken)
            }
            _ => None,
        })
        .collect();
    taken.sort();
    taken
}

#[test]
fn a_copied_function_takes_only_the_globals_it_reaches() {
    let unused = "let big = [1, 2, 3]\nfn other() {\n    print(big)\n}\n";
    let alone = "fn one() -> number {\n    return 1\n}\none";
    assert_eq!(
        globals_of(&format!("{unused}{alone}")),
        [Vec::<String>::new()]
    );
    let chain = "let base = 5\nfn add(n: number) -> number {\n    return n + base\n}\nfn twice(n: number) -> number {\n    return add(add(n))\n}\ntwice";
    assert_eq!(globals_of(&format!("{unused}{chain}")), [["add", "base"]]);
    let around = "fn even(n: number) -> bool {\n    return n == 0 || odd(n - 1)\n}\nfn odd(n: number) -> bool {\n    return n != 0 && even(n - 1)\n}\neven";
    assert_eq!(globals_of(&format!("{unused}{around}")), [["even", "odd"]]);
    let inner = "let step = 2\nfn make() {\n    return fn() {\n        return fn(n: number) -> number { return n + step }\n    }\n}\nmake";
    assert_eq!(globals_of(&format!("{unused}{inner}")), [["step"]]);
    let instance = "let rate = 2\nstruct Item {\n    price: number,\n\n    fn total(self) -> number {\n        return self.price * rate\n    }\n}\nItem { price: 1 }";
    assert_eq!(globals_of(&format!("{unused}{instance}")), [["rate"]]);
    assert_eq!(globals_of(&format!("{unused}[1, 2]")).len(), 0);
}

#[test]
fn a_task_finds_every_global_its_functions_use() {
    let task = |setup: &str, call: &str| {
        string(&format!(
            "let out = channel()\n{setup}\n{call}\n\"${{receive(out)}}\""
        ))
    };
    let run = "fn run(f: any, n: any) {\n    send(out, f(n))\n}";
    let add = "let base = 5\nfn add(n: any) -> any {\n    return n + base\n}";
    assert_eq!(task(&format!("{run}\n{add}"), "spawn(run, add, 1)"), "6");
    assert_eq!(
        task(
            &format!("{run}\n{add}\nlet tools = [{{ go: add }}]"),
            "spawn(run, fn(n: any) -> any { return tools[0].go(n) }, 1)"
        ),
        "6"
    );
    assert_eq!(
        task(
            &format!(
                "{run}\n{add}\nfn wrap(f: any) -> any {{\n    return fn(n: any) -> any {{ return f(n) * 2 }}\n}}"
            ),
            "spawn(run, wrap(add), 1)"
        ),
        "12"
    );
    assert_eq!(
        task(
            &format!(
                "{add}\nstruct Item {{\n    n: number,\n\n    fn sum(self) -> any {{\n        return add(self.n)\n    }}\n}}\nfn work(item: any) {{\n    send(out, item.sum())\n}}"
            ),
            "spawn(work, Item { n: 2 })"
        ),
        "7"
    );
    assert_eq!(
        task(
            "enum Size {\n    Of(any),\n}\nlet size = Size.Of([1, 2])\nfn work() {\n    match size {\n        Size.Of(items) => send(out, items.map(fn(n: any) -> any { return n + len(items) })),\n    }\n}",
            "spawn(work)"
        ),
        "[3, 4]"
    );
    assert_eq!(
        task(
            "let most = 3\nfn small(n: number) -> number\n    requires n < most\n    ensures result < most\n{\n    return n\n}\nfn work() {\n    send(out, small(2))\n}",
            "spawn(work)"
        ),
        "2"
    );
    assert_eq!(
        task(
            &format!(
                "{add}\nfn inner(n: number) {{\n    send(out, add(n))\n}}\nfn outer(n: number) {{\n    base = 10\n    spawn(inner, n)\n}}"
            ),
            "spawn(outer, 1)"
        ),
        "11"
    );
    assert_eq!(
        task(
            &format!("{add}\nlet given = channel()\nfn give() {{\n    send(given, add)\n}}"),
            "spawn(give)\nsend(out, receive(given)(3))"
        ),
        "8"
    );
}

#[test]
fn a_task_keeps_what_two_globals_share_as_it_was_at_the_spawn() {
    let program = "let out = channel()\nlet a: list = [1]\nlet b = { items: a }\npush(a, a)\nlet count = 1\nfn change() {\n    push(a, 2)\n    count = count + 1\n}\nfn work() {\n    change()\n    send(out, \"${len(b.items)} ${len(a[1])} ${count}\")\n}\nspawn(work)\npush(a, 3)\npush(a, 4)\ncount = 10\nlet got = receive(out)\n\"${got} ${len(b.items)} ${count}\"";
    assert_eq!(string(program), "3 3 2 4 10");
}

#[test]
fn a_task_uses_the_globals_of_each_module_its_functions_come_from() {
    let files = [
        (
            "counter.kp",
            "let hits = 0\nlet unused = [1]\nfn step() -> number {\n    return 1\n}\nfn bump() -> number {\n    hits = hits + step()\n    return hits\n}\nfn peek() -> number {\n    return hits\n}\n",
        ),
        (
            "main.kp",
            "import counter from \"counter.kp\"\nimport { bump } from \"counter.kp\"\nlet hits = 40\nlet out = channel()\nfn work(f: any) {\n    counter.bump()\n    f()\n    send(out, \"${counter.peek()} ${hits}\")\n}\nbump()\nspawn(work, bump)\n\"${receive(out)} ${counter.peek()}\"",
        ),
    ];
    match crate::testing::run_files("task-modules", &files).unwrap() {
        Some(Value::Str(text)) => assert_eq!(text.as_str(), "3 40 1"),
        other => panic!("expected a string, got {other:?}"),
    }
}

#[test]
fn a_copied_function_names_a_global_that_was_not_there_yet() {
    let program = "let out = channel()\nfn late() -> any {\n    return missing + 1\n}\nsend(out, late)\nlet missing = 1\nlet copy = receive(out)\ncopy()";
    let error = error(program);
    assert_eq!(
        (error.line, error.message.as_str()),
        (3, "'missing' is not defined")
    );
}

#[test]
fn a_kernel_in_a_copied_function_finds_the_struct_it_returns() {
    let program = "struct Point {\n    x: number,\n    y: number,\n}\nfn make(hits: list<number>, x: number) -> Point {\n    hits[0] = hits[0] + 1\n    return Point { x: x, y: 2 }\n}\nfn pass(hits: list<number>, x: number) -> Point {\n    return make(hits, x)\n}\n[pass, [0]]";
    let Some(Value::List(made)) = crate::testing::run(program).unwrap() else {
        panic!("expected a list");
    };
    let values = super::unpack(&super::pack(&made.borrow().to_vec()));
    let mut vm = crate::vm::Vm::task(std::path::Path::new("."));
    vm.preemptive = false;
    let caller = "fn call(pass: any, hits: any) -> any {\n    let last = none\n    for n in range(500) {\n        last = pass(hits, n)\n    }\n    return [last.x, last.y, hits[0]]\n}\ncall";
    let caller = crate::testing::run(caller).unwrap().unwrap();
    let got = vm.call(caller, values).unwrap();
    assert_eq!(got.to_string(), "[499, 2, 500]");
}

#[test]
fn code_that_goes_from_task_to_task_is_not_copied_again() {
    let function = crate::testing::run("fn f() {\n}\nf").unwrap().unwrap();
    let code = |graph: &super::Graph| {
        graph
            .nodes
            .iter()
            .find_map(|node| match node {
                super::Node::Function(proto, ..) => Some(std::sync::Arc::as_ptr(proto) as usize),
                _ => None,
            })
            .unwrap()
    };
    let first = super::pack(&[function]);
    let sent = code(&first);
    let again = std::thread::spawn(move || code(&super::pack(&super::unpack(&first))));
    assert_eq!(again.join().unwrap(), sent);
}

#[test]
fn a_range_waits_for_its_task_as_two_numbers() {
    let graph = super::pack(&[Value::range(2, 3_000_000)]);
    assert!(matches!(
        graph.nodes[..],
        [super::Node::Range(2, 3_000_000)]
    ));
    let program = "let out = channel()\nfn work(xs: list, none_left: list) {\n    push(xs, \"end\")\n    push(none_left, true)\n    send(out, \"${xs} ${none_left}\")\n}\nlet xs = range(3)\nspawn(work, xs, range(4, 4))\n\"${receive(out)} ${len(xs)}\"";
    assert_eq!(string(program), "[0, 1, 2, \"end\"] [true] 3");
}

const LONG: &str = "fn fib(n: number) -> number {
    if n < 2 {
        return n
    }
    return fib(n - 1) + fib(n - 2)
}
fn long(kind: number) -> number {
    let total = kind
    let items = [1, 2, 3]
    if kind == 0 {
        let i = 0
        while i < 20000000 {
            total = (total + i * 7) % 1000003
            i = i + 1
        }
    }
    if kind == 1 {
        for i in range(3, 20000000) {
            total = (total + i * 7) % 1000003
        }
    }
    if kind == 2 {
        for i in range(5000000) {
            push(items, i)
        }
        for item in items {
            total = (total + item * 7) % 1000003
            if item % 1000 == 0 {
                push(items, total)
            }
            if len(items) > 5100000 {
                break
            }
        }
    }
    if kind == 3 {
        for _ in range(2) {
            total = total + fib(32)
        }
    }
    if kind == 4 {
        for _ in range(2) {
            for i in range(10000000) {
                total = (total + i * 7) % 1000003
            }
        }
    }
    return total + len(items)
}
";

#[test]
fn a_native_loop_that_gives_way_again_and_again_ends_with_the_right_result() {
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let program = format!(
        "{LONG}let out = channel()
let questions = channel()
fn work(kind: number) {{
    send(out, [kind, long(kind)])
}}
fn answer() {{
    while true {{
        send(receive(questions), true)
    }}
}}
for _ in range({workers} * 4) {{
    spawn(answer)
}}
let want = [0, 1, 2, 3, 4].map(long)
for n in range({workers}) {{
    spawn(work, n % 5)
}}
let reply = channel()
send(questions, reply)
let right = true
let left = {workers}
while left > 0 {{
    select {{
        yes = receive(reply) => send(questions, reply)
        got = receive(out) => {{
            right = right && got[1] == want[got[0]]
            left = left - 1
        }}
    }}
}}
\"${{right}}\""
    );
    assert_eq!(string(&program), "true");
}

#[test]
fn a_large_copy_shares_the_text_and_the_field_names_that_were_shared() {
    let program = "let word = \"wo\" + \"rd\"\nlet made = range(100).map(fn(n) { return { n: n, word: word } })\npush(made, { n: 100, word: \"wo\" + \"rd\" })\nmade";
    let made = crate::testing::run(program).unwrap().unwrap();
    let expected = made.to_string();
    let graph = super::pack(&[made]);
    let shown = |graph: &super::Graph| {
        let copies = super::unpack(graph);
        let [Value::List(rows)] = &copies[..] else {
            panic!("expected a list");
        };
        let row = |at: usize| {
            let Some(Value::Record(row)) = rows.borrow().get(at) else {
                panic!("expected a record");
            };
            let row = row.borrow();
            let Some(Value::Str(word)) = row.get("word") else {
                panic!("expected a word");
            };
            (std::rc::Rc::clone(&row.shape), word)
        };
        let (late, later, last) = (row(80), row(90), row(100));
        assert!(std::rc::Rc::ptr_eq(&row(0).0, &late.0));
        assert!(std::rc::Rc::ptr_eq(&late.0, &last.0));
        assert!(std::rc::Rc::ptr_eq(&late.1, &later.1));
        assert!(!std::rc::Rc::ptr_eq(&late.1, &last.1));
        copies[0].to_string()
    };
    std::thread::scope(|scope| {
        let copies = [(); 4].map(|()| scope.spawn(|| shown(&graph)));
        for copy in copies {
            assert_eq!(copy.join().unwrap(), expected);
        }
    });
}

#[test]
fn a_flat_list_of_one_text_is_packed_once_however_long_the_text() {
    let large = "x".repeat(1_000_000);
    for (text, most_apart) in [(large.as_str(), 0), ("short", 1024 / 53)] {
        let bytes = std::rc::Rc::new(text.as_bytes().to_vec());
        for shared in [Value::str(text), Value::Bytes(bytes)] {
            let graph = super::pack(&[Value::list(vec![shared; 10_000])]);
            let [super::Node::List(items), kept] = &graph.nodes[..] else {
                panic!("expected a list and what it shares");
            };
            assert!(matches!(kept, super::Node::Text(_) | super::Node::Bytes(_)));
            let apart = items
                .iter()
                .filter(|item| !matches!(item, super::Slot::Node(1)))
                .count();
            assert_eq!(apart, most_apart);
            let copies = super::unpack(&graph);
            let Value::List(items) = &copies[0] else {
                panic!("expected a list");
            };
            let same = match (items.borrow().get(5_000), items.borrow().get(9_999)) {
                (Some(Value::Str(one)), Some(Value::Str(other))) => {
                    std::rc::Rc::ptr_eq(&one, &other)
                }
                (Some(Value::Bytes(one)), Some(Value::Bytes(other))) => {
                    std::rc::Rc::ptr_eq(&one, &other)
                }
                _ => false,
            };
            assert!(same);
        }
    }
}

#[test]
fn a_change_to_one_copy_is_not_seen_in_another() {
    let program = "let word = \"wo\" + \"rd\"\nlet row = { word: word, tags: [word] }\n[row, row]";
    let graph = super::pack(&[crate::testing::run(program).unwrap().unwrap()]);
    let change = crate::testing::run(
        "fn change(rows: any) {\n    rows[0].word = rows[0].word + \"s\"\n    push(rows[1].tags, 1)\n}\nchange",
    )
    .unwrap()
    .unwrap();
    let first = super::unpack(&graph);
    crate::vm::Vm::task(std::path::Path::new("."))
        .call(change, first.clone())
        .unwrap();
    assert_eq!(
        first[0].to_string(),
        "[{word: \"words\", tags: [\"word\", 1]}, {word: \"words\", tags: [\"word\", 1]}]"
    );
    assert_eq!(
        super::unpack(&graph)[0].to_string(),
        "[{word: \"word\", tags: [\"word\"]}, {word: \"word\", tags: [\"word\"]}]"
    );
}

#[test]
fn a_graph_counts_what_every_kind_of_node_holds() {
    use super::{Graph, Node, PortableEnum, Slot};
    let long = || "x".repeat(1_000_000);
    let text = || Slot::Str(long());
    let bytes = || Slot::Bytes(vec![0; 1_000_000]);
    let nodes = vec![
        Node::List(vec![text()]),
        Node::Range(0, 125_000),
        Node::Text(long()),
        Node::Bytes(vec![0; 1_000_000]),
        Node::Shape(vec![long()]),
        Node::Record(0, vec![bytes()]),
        Node::Cell(text()),
        Node::Globals(std::sync::Arc::default(), vec![(0, bytes())]),
        Node::StructDef(
            String::new(),
            Vec::new(),
            std::sync::Arc::from([]),
            vec![(String::new(), text())],
        ),
        Node::StructDef(
            String::new(),
            vec![long()],
            std::sync::Arc::from([]),
            Vec::new(),
        ),
        Node::Instance(0, vec![text()]),
        Node::EnumDef(PortableEnum {
            name: String::new(),
            variants: vec![(long(), 0)],
        }),
        Node::Enum(0, 0, vec![text()]),
    ];
    for node in nodes {
        let size = node.size();
        assert!((1_000_000..1_001_000).contains(&size), "{size}");
    }
    let root = Graph {
        nodes: Vec::new(),
        roots: vec![text()],
    };
    assert!(root.size() >= 1_000_000);
    let endless = Graph {
        nodes: vec![Node::Range(i64::MIN, i64::MAX), Node::Range(0, i64::MAX)],
        roots: Vec::new(),
    };
    assert!(endless.size() > 1 << 50);
}

#[test]
fn every_task_at_a_loop_gets_its_turn_whatever_loops_the_others_are_at() {
    for tasks in ["aaab", "aaabb", "abab", "aaaaab", "aaabbbc", "a"] {
        let mut waiting: VecDeque<(usize, char)> = tasks.chars().enumerate().collect();
        let mut turns = vec![0; tasks.len()];
        for _ in 0..60 {
            let first = waiting[0];
            let (mut met, left) = super::together(waiting, 4, |task| task.1 == first.1);
            assert_eq!(met[0], first);
            assert!([1, 2, 4].contains(&met.len()));
            met.iter().for_each(|task| turns[task.0] += 1);
            waiting = left;
            waiting.append(&mut met);
        }
        assert!(turns.iter().all(|turns| *turns >= 10), "{tasks}: {turns:?}");
    }
}
