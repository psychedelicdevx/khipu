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
fn a_task_waiting_on_a_channel_is_named_when_the_program_ends() {
    let program =
        "fn waiter() {\n    receive(channel())\n}\nfn done() {\n}\nspawn(waiter)\nspawn(done)";
    crate::testing::run(program).unwrap();
    assert_eq!(
        super::still_waiting(std::time::Duration::from_secs(10)),
        vec![std::sync::Arc::from("waiter")]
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
