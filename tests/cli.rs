use std::process::Command;

#[cfg(unix)]
#[path = "common/port.rs"]
mod port;

fn khipu(args: &[&str], dir: &std::path::Path) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_command_line_names_what_went_wrong() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    for (args, usage) in [
        (vec!["fmt"], "usage: khipu fmt [--check] <file.kp>...\n"),
        (
            vec!["test", "--jobs"],
            "usage: khipu test [--only <text>] [--slowest] [--jobs <number>] [--update] [--record <folder>] [<file.kp> or <folder>]...\n",
        ),
        (vec!["check"], "usage: khipu check <file.kp>...\n"),
        (vec!["web"], "usage: khipu web <file.kp> [-o page.html]\n"),
    ] {
        assert_eq!(khipu(&args, &dir), (2, String::new(), usage.to_string()));
    }

    for args in [
        vec!["missing.kp"],
        vec!["fmt", "missing.kp"],
        vec!["test", "missing.kp"],
        vec!["check", "missing.kp"],
    ] {
        let (code, out, err) = khipu(&args, &dir);
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
        assert!(
            err.starts_with("could not read missing.kp: "),
            "{args:?}: {err}"
        );
    }

    let broken = dir.join("broken.kp");
    std::fs::write(&broken, "let x = (1 + 2\n").unwrap();
    let (code, _, err) = khipu(&["broken.kp"], &dir);
    assert_eq!(code, 1);
    assert!(err.contains("broken.kp:1"), "{err}");
    assert!(err.contains("expected ')', got end of line"), "{err}");

    let (code, _, err) = khipu(&["run"], &dir);
    assert_eq!(code, 1);
    assert!(err.starts_with("error: "), "{err}");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_command_line_explains_itself() {
    let dir = std::env::temp_dir().join(format!("khipu-help-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("args.kp"), "print(Process.args())\n").unwrap();
    std::fs::write(dir.join("messy.kp"), "print( 1 )\n").unwrap();

    let version = concat!("khipu ", env!("CARGO_PKG_VERSION"), "\n");
    for word in ["--version", "-V"] {
        assert_eq!(
            khipu(&[word], &dir),
            (0, version.to_string(), String::new())
        );
    }
    let (code, overview, err) = khipu(&["--help"], &dir);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(overview.contains("\n  fmt "), "{overview}");
    for args in [["-h"], ["help"]] {
        assert_eq!(khipu(&args, &dir), (0, overview.clone(), String::new()));
    }
    let (code, about, _) = khipu(&["help", "fmt"], &dir);
    assert_eq!(code, 0);
    assert!(about.starts_with("usage: khipu fmt "), "{about}");
    for args in [vec!["fmt", "--help"], vec!["fmt", "messy.kp", "-h"]] {
        assert_eq!(khipu(&args, &dir), (0, about.clone(), String::new()));
    }
    assert!(khipu(&["run", "--help"], &dir).1.contains("khipu run"));

    let (_, said, _) = khipu(&["args.kp", "--help", "--json"], &dir);
    assert_eq!(said, "[\"--help\", \"--json\"]\n");

    for (args, message) in [
        (
            vec!["tset", "args.kp"],
            "error: no command or file 'tset'; did you mean 'test'?\n",
        ),
        (
            vec!["help", "tset"],
            "error: no command or file 'tset'; did you mean 'test'?\n",
        ),
        (
            vec!["--jsno", "args.kp"],
            "error: no option '--jsno'; did you mean '--json'?\n",
        ),
        (
            vec!["fmt", "--chekc", "messy.kp"],
            "error: khipu fmt has no option '--chekc'; did you mean '--check'?\n",
        ),
        (
            vec!["add", "colors"],
            "usage: khipu add <name> <git url[#tag] or path:folder>\n",
        ),
        (
            vec!["rename", "area"],
            "usage: khipu rename [--dry-run] <name> <new name>\n",
        ),
        (
            vec!["completions", "tcsh"],
            "error: no completions for 'tcsh'; there are some for zsh, bash, fish\n",
        ),
        (
            vec!["check", "--json"],
            "{\"kind\":\"error\",\"message\":\"usage: khipu check <file.kp>...\"}\n",
        ),
    ] {
        assert_eq!(
            khipu(&args, &dir),
            (2, String::new(), message.to_string()),
            "{args:?}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_program_can_come_from_the_command_line_from_a_pipe_or_from_a_script() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Stdio;
    let dir = std::env::temp_dir().join(format!("khipu-script-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("lib.kp"), "let word = \"found\"\n").unwrap();
    let ok = |out: &str| (0, out.to_string(), String::new());

    assert_eq!(khipu(&["-e", "print(1 + 2)"], &dir), ok("3\n"));
    let source = "import { word } from \"lib.kp\"\nprint(word, Process.args())";
    assert_eq!(
        khipu(&["--allow", "none", "-e", source, "--json", "a.kp"], &dir),
        ok("found [\"--json\", \"a.kp\"]\n")
    );
    let (code, _, err) = khipu(&["-e", "print(x)"], &dir);
    assert_eq!(code, 1);
    assert!(err.contains(" --> -e:1"), "{err}");
    assert_eq!(
        khipu(&["-e"], &dir),
        (
            2,
            String::new(),
            "error: -e needs a program, such as 'print(1)'\n".into()
        )
    );

    let piped = |source: &str| {
        use std::io::Write;
        let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
            .args(["-", "--help"])
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
        (
            out.status.code().unwrap(),
            text(out.stdout),
            text(out.stderr),
        )
    };
    assert_eq!(piped(source), ok("found [\"--help\"]\n"));
    let (code, _, err) = piped("let x = 1\nlet x: string = 2\n");
    assert_eq!(code, 1);
    assert!(err.contains(" --> -:2"), "{err}");

    let script = format!("#!{}\nprint(Process.args())\n", env!("CARGO_BIN_EXE_khipu"));
    let path = dir.join("tool");
    std::fs::write(&path, &script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(&path).args(["--json", "b"]).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "[\"--json\", \"b\"]\n"
    );
    assert_eq!(khipu(&["fmt", "--check", "tool"], &dir), ok(""));
    std::fs::write(dir.join("late.kp"), "print(1)\n#!/usr/bin/env khipu\n").unwrap();
    assert!(
        khipu(&["late.kp"], &dir).2.contains("late.kp:2"),
        "a script line belongs on the first line"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_project_of_every_kind_passes_its_own_tests() {
    let dir = std::env::temp_dir().join(format!("khipu-new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("My Shop")).unwrap();
    let ok = |out: &str| (0, out.to_string(), String::new());

    assert_eq!(
        khipu(&["new", "hello"], &dir),
        ok("created hello; run it with: cd hello && khipu run\n")
    );
    assert_eq!(
        khipu(&["run"], &dir.join("hello")),
        ok("hello from hello\n")
    );
    assert_eq!(
        khipu(&["new", "--server", "api"], &dir),
        ok("created api; run it with: cd api && khipu run\n")
    );
    assert_eq!(
        khipu(&["new", "text", "--package"], &dir),
        ok("created text; test it with: cd text && khipu test main.kp\n")
    );
    assert_eq!(
        khipu(&["init"], &dir.join("My Shop")),
        ok("created khipu.json for my-shop; run it with: khipu run\n")
    );
    for project in ["hello", "api", "text", "My Shop"] {
        let folder = dir.join(project);
        for command in [vec!["fmt", "--check"], vec!["check"]] {
            let args = [command, vec!["main.kp"]].concat();
            assert_eq!(khipu(&args, &folder), ok(""), "{project}: {args:?}");
        }
        let (code, out, err) = khipu(&["test", "main.kp"], &folder);
        assert_eq!(code, 0, "{project}: {out}{err}");
        assert!(!out.contains("\n0 passed"), "{project}: {out}");
        assert!(folder.join(".gitignore").exists());
    }
    assert_eq!(
        khipu(&["add", "text", "path:../text"], &dir.join("hello")).0,
        0
    );

    for (args, code, message) in [
        (
            vec!["new", "hello"],
            1,
            "error: hello already exists; run khipu init in it to start a project there\n",
        ),
        (
            vec!["new", "Hello"],
            1,
            "error: 'Hello' is not a valid project name (use lowercase letters, digits, - and _)\n",
        ),
        (
            vec!["new", "--server", "--package", "both"],
            1,
            "error: a project is one of --server and --package, not both\n",
        ),
        (
            vec!["new"],
            2,
            "usage: khipu new [--server|--package] <name>\n",
        ),
    ] {
        assert_eq!(khipu(&args, &dir), (code, String::new(), message.into()));
    }
    let kept = "print(1)\n";
    std::fs::create_dir(dir.join("kept")).unwrap();
    std::fs::write(dir.join("kept/main.kp"), kept).unwrap();
    assert_eq!(khipu(&["init"], &dir.join("kept")).0, 0);
    assert_eq!(
        std::fs::read_to_string(dir.join("kept/main.kp")).unwrap(),
        kept
    );
    assert_eq!(
        khipu(&["init"], &dir.join("kept")).2,
        "error: khipu.json already exists here\n"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn the_completion_scripts_are_read_by_their_shells() {
    let dir = std::env::temp_dir().join(format!("khipu-complete-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(dir.join("a b.kp"), "").unwrap();
    std::fs::write(dir.join("notes.txt"), "").unwrap();
    for shell in ["zsh", "bash", "fish"] {
        let (code, script, _) = khipu(&["completions", shell], &dir);
        assert_eq!(code, 0);
        std::fs::write(dir.join(shell), script).unwrap();
        if let Ok(read) = Command::new(shell).arg("-n").arg(dir.join(shell)).output() {
            let said = String::from_utf8_lossy(&read.stderr);
            assert!(read.status.success(), "{shell}: {said}");
        }
    }
    let complete = |words: &str, at: usize| {
        let script = format!(
            "source ./bash; COMP_WORDS=({words}); COMP_CWORD={at}; _khipu; printf '%s|' \"${{COMPREPLY[@]}}\""
        );
        let bash = Command::new("bash")
            .args(["--norc", "-c", &script])
            .current_dir(&dir)
            .output();
        bash.map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    if complete("khipu", 1).is_ok() {
        assert_eq!(complete("khipu expl", 1).unwrap(), "explain|");
        assert_eq!(complete("khipu fmt --", 2).unwrap(), "--check|");
        assert_eq!(complete("khipu check ''", 2).unwrap(), "lib|a b.kp|");
        assert_eq!(
            complete("khipu explain K20", 2).unwrap().split('|').next(),
            Some("K201")
        );
        assert_eq!(complete("khipu completions f", 2).unwrap(), "fish|");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_loop_that_gave_way_fails_where_it_would_have() {
    let dir = std::env::temp_dir().join(format!("khipu-gave-way-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    for (head, at) in [("range(3, 20000000)", 19999988), ("items", 19999992)] {
        let program = format!(
            "let out = channel()
let few = [1, 2]
fn busy() {{
    let i = 0
    while i < 100000000 {{
        i = i + 1
    }}
    send(out, i)
}}
fn walk(items: list<number>) {{
    let seen = 0
    for i in {head} {{
        seen = seen + 1
        if i == 19999990 {{
            seen = few[seen]
        }}
    }}
    send(out, seen)
}}
let items = [1]
for i in range(20000000) {{
    push(items, i)
}}
for _ in range({workers} * 2) {{
    spawn(busy)
}}
spawn(walk, items)
for _ in range({workers} * 2 + 1) {{
    receive(out)
}}"
        );
        std::fs::write(dir.join("p.kp"), program).unwrap();
        let (code, _, err) = khipu(&["p.kp"], &dir);
        assert_eq!(code, 1);
        let wanted = format!(
            "error[K401]: in a spawned task: index {at} is out of range, the length is 2\n  --> p.kp:15"
        );
        assert!(err.contains(&wanted), "{err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_kernel_fault_inside_a_spawned_task_is_the_task_error() {
    let dir = std::env::temp_dir().join(format!("khipu-task-fault-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("fault.kp"),
        "let xs = [1, 2]\nlet done = channel()\nfn walk(n: number) {\n    let total = 0\n    for i in range(n) {\n        total = total + xs[i]\n    }\n    send(done, total)\n}\nspawn(walk, 5)\nreceive(done)\n",
    )
    .unwrap();
    let (code, out, err) = khipu(&["fault.kp"], &dir);
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert!(
        err.starts_with(
            "error[K401]: in a spawned task: index 2 is out of range, the length is 2\n --> fault.kp:6\n"
        ),
        "{err}"
    );
    assert!(
        err.contains("\n  = with total = 3, i = 2\n  = in walk(n = 5)"),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_loop_without_an_end_leaves_the_other_tasks_their_turns() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-endless-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("endless.kp"),
        "let results = channel()\nfn walk(turns: number) {\n    let total = 0\n    let i = 0\n    while i < turns {\n        total = (total + i) % 1000003\n        i = i + 1\n    }\n    let own = channel()\n    spawn(fn() {\n        send(own, total)\n    })\n    send(results, receive(own))\n}\nlet tasks = Process.args()[0].to_number() ?? 0\nfor _ in range(tasks) {\n    spawn(walk, 1 / 0)\n}\nfor _ in range(100) {\n    spawn(walk, 300000)\n}\nlet sum = 0\nfor _ in range(100) {\n    sum = sum + receive(results)\n}\nprint(sum)\n",
    )
    .unwrap();
    let few = std::thread::available_parallelism().map_or(4, std::num::NonZero::get) / 2;
    let (code, out, err) = khipu(&["endless.kp", &few.to_string()], &dir);
    assert_eq!((code, out.as_str()), (0, "71500300\n"), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_module_that_a_task_imports_keeps_its_sum_when_its_loop_is_asked_to_give_way() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-paused-module-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("count.kp"),
        "fn one(total: number, i: number) -> number
    requires i != 40000
{
    return 1
}
fn count(n: number) -> number {
    let total = 0
    for i in range(n) {
        total = total + one(total, i)
    }
    return total
}
let done = count(50000)
",
    )
    .unwrap();
    let load = "struct Point {
    x: number
}
fn load(out: channel) {
    let points = range(20000).map(fn(n) { return Point { x: n } })
    for i in range(2) {
        points[i].x = points[i].x + 1
    }
    import { done } from \"count.kp\"
    send(out, done)
}
";
    let tests: String = (0..6)
        .map(|n| {
            format!(
                "test \"{n}\" fails \"(total = 40000, i = 40000)\" {{
    let out = channel()
    for _ in range(40) {{
        spawn(load, out)
    }}
    receive(out)
}}
"
            )
        })
        .collect();
    std::fs::write(dir.join("load.kp"), format!("{load}{tests}")).unwrap();
    let (code, out, err) = khipu(&["test", "load.kp"], &dir);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.ends_with("6 passed, 0 failed\n"), "{out}{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_program_whose_tasks_all_fail_at_once_shows_one_error() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-one-error-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("fail.kp"),
        "fn small(n: number) -> number\n    requires n < 5\n{\n    return n\n}\nfor _ in range(100) {\n    spawn(fn() { small(9) })\n}\nreceive(channel())\n",
    )
    .unwrap();
    for _ in 0..40 {
        let (code, out, err) = khipu(&["fail.kp"], &dir);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        assert_eq!(err.matches("error[K501]").count(), 1, "{err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_module_that_waits_parks_the_task_that_imports_it() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-waiting-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    let waits = "let ready = channel()
spawn(fn() {
    send(ready, 40)
})
";
    write(
        "low.kp",
        &format!("print(\"low\")\n{waits}let low = receive(ready)\n"),
    );
    write(
        "middle.kp",
        &format!("import {{ low }} from \"low.kp\"\n{waits}let middle = low + receive(ready)\n"),
    );
    write(
        "top.kp",
        &format!(
            "{waits}let first = receive(ready)\nimport {{ middle }} from \"middle.kp\"\nlet top = first + middle\n"
        ),
    );
    let tasks = "let out = channel()
fn load(n: number) {
    let sum = n
    for _ in range(2) {
        import { top } from \"top.kp\"
        import { low } from \"low.kp\"
        sum = sum + top + low
    }
    send(out, sum)
}
for n in range(40) {
    spawn(load, n)
}
let all = 0
for _ in range(40) {
    all = all + receive(out)
}
print(all)
";
    write("tasks.kp", tasks);
    let lows = "low\n".repeat(40);
    assert_eq!(
        khipu(&["tasks.kp"], &dir),
        (0, format!("{lows}{}\n", 780 + 40 * 320), String::new())
    );

    write(
        "round.kp",
        &format!("{waits}let a = receive(ready)\nimport {{ b }} from \"back.kp\"\n"),
    );
    write(
        "back.kp",
        &format!("{waits}let b = receive(ready)\nimport {{ a }} from \"round.kp\"\n"),
    );
    write(
        "breaks.kp",
        &format!(
            "{waits}fn half(n: number) -> number\n    requires n > 40\n{{\n    return n / 2\n}}\nlet a = half(receive(ready))\n"
        ),
    );
    for (name, found) in [
        (
            "round.kp",
            "round.kp is part of an import loop\n --> back.kp:6\n",
        ),
        (
            "breaks.kp",
            "half requires n > 40 (n = 40)\n  --> breaks.kp:10\n",
        ),
    ] {
        write("flat.kp", &format!("import {{ a }} from \"{name}\"\n"));
        write(
            "task.kp",
            &format!(
                "let out = channel()\nspawn(fn() {{\n    import {{ a }} from \"{name}\"\n    send(out, a)\n}})\nreceive(out)\n"
            ),
        );
        let (code, _, flat) = khipu(&["flat.kp"], &dir);
        let (task_code, _, task) = khipu(&["task.kp"], &dir);
        assert_eq!((code, task_code), (1, 1), "{flat}{task}");
        assert!(flat.contains(found), "{flat}");
        assert_eq!(task.replacen("in a spawned task: ", "", 1), flat);
    }

    write(
        "never.kp",
        "let empty = channel()\nlet never = receive(empty)\n",
    );
    write(
        "ends.kp",
        "fn stuck() {\n    import { never } from \"never.kp\"\n}\nspawn(stuck)\nlet other = channel()\nspawn(fn() { send(other, 1) })\nprint(receive(other))\n",
    );
    let (code, out, err) = khipu(&["ends.kp"], &dir);
    assert_eq!((code, out.as_str()), (0, "1\n"), "{err}");
    assert!(err.is_empty() || err.contains(": stuck\n"), "{err}");

    write(
        "events.kp",
        "print(\"begins\")\nlet pipe = channel()\nsend(pipe, Math.random())\nlet done = receive(pipe) + Math.random()\nprint(\"ends\")\n",
    );
    write(
        "many.kp",
        "let out = channel()\nfn load(n: number) {\n    import { done } from \"events.kp\"\n    send(out, \"${n} ${done}\")\n}\nfor n in range(12) {\n    spawn(load, n)\n}\nfor _ in range(12) {\n    print(receive(out))\n}\n",
    );
    for _ in 0..5 {
        let recorded = khipu(&["--record", "many.tape", "many.kp"], &dir);
        assert_eq!(recorded.0, 0, "{}", recorded.2);
        assert_eq!(khipu(&["replay", "many.tape"], &dir), recorded);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_test_waits_for_an_answer_that_a_task_of_an_earlier_test_gives() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-answer-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut program = "let questions = channel()
fn echo() {
    while true {
        send(receive(questions), 1)
    }
}
fn work() {
    let back = channel()
    send(questions, back)
    let xs = [1]
    print(xs[receive(back) + 4])
}
test \"starts\" {
    spawn(echo)
}
"
    .to_string();
    for i in 0..200 {
        program += &format!(
            "test \"work {i}\" fails \"index 5 is out of range\" {{\n    spawn(work)\n}}\n"
        );
    }
    std::fs::write(dir.join("ask.kp"), program).unwrap();
    let (code, out, err) = khipu(&["test", "ask.kp"], &dir);
    assert_eq!(code, 0, "{err}");
    assert!(out.ends_with("201 passed, 0 failed\n"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn gives_way(name: &str, endless: &str, tasks: usize) {
    let dir = std::env::temp_dir().join(format!("khipu-cli-way-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let program = format!(
        "let out = channel()
let questions = channel()
fn fib(n: number) -> number {{
    if n < 2 {{
        return n
    }}
    return fib(n - 1) + fib(n - 2)
}}
fn forever(seed: number) {{
    let total = seed
    let items = range(1000).map(fn(n) {{ return n }})
    let i = 0
{endless}
    send(out, \"never\")
}}
fn answer() {{
    while true {{
        send(receive(questions), \"a waiting task\")
    }}
}}
for _ in range({tasks}) {{
    spawn(answer)
}}
for seed in range({tasks}) {{
    spawn(forever, seed)
}}
for _ in range(20) {{
    spawn(fn() {{ send(out, \"a new task\") }})
    print(receive(out))
    let reply = channel()
    send(questions, reply)
    print(receive(reply))
}}
"
    );
    std::fs::write(dir.join("way.kp"), program).unwrap();
    let (ended, out, err) = within_a_minute(&dir, "way.kp");
    let answers = out.lines().count();
    let missing = ["a new task", "a waiting task"][answers % 2];
    assert!(
        ended,
        "{name}: {missing} got no turn in 60 s, after {answers} answers\n{err}"
    );
    assert_eq!(
        out,
        "a new task\na waiting task\n".repeat(20),
        "{name}: {err}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

fn within_a_minute(dir: &std::path::Path, file: &str) -> (bool, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(file)
        .current_dir(dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut ended = false;
    while !ended && std::time::Instant::now() < limit {
        std::thread::sleep(std::time::Duration::from_millis(5));
        ended = child.try_wait().unwrap().is_some();
    }
    let _ = child.kill();
    let done = child.wait_with_output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (ended, text(&done.stdout), text(&done.stderr))
}

#[cfg(unix)]
#[test]
fn a_task_that_holds_a_worker_with_a_loop_does_not_keep_new_tasks_waiting() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-held-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let made = Command::new("mkfifo").arg(dir.join("pipe")).status();
    assert!(made.unwrap().success());
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let program = format!(
        "let small = channel()
fn tiny(n: number) {{
    send(small, n)
}}
fn endless() {{
    let i = 0
    while true {{
        i = i + 1
        let text = [i, \"${{i}}\"]
        if len(text) > 5 {{
            print(text)
        }}
    }}
}}
fn hold() {{
    File.read(\"pipe\")
}}
for _ in range({workers}) {{
    spawn(endless)
}}
spawn(hold)
for n in range(3000) {{
    spawn(tiny, n)
}}
let total = 0
for _ in range(3000) {{
    total = total + receive(small)
}}
print(total)
"
    );
    std::fs::write(dir.join("held.kp"), program).unwrap();
    let (ended, out, err) = within_a_minute(&dir, "held.kp");
    assert!(ended, "a new task got no turn in 60 s\n{err}");
    assert_eq!(out, "4498500\n", "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn loops_without_an_end_give_way_to_a_new_task_and_to_a_waiting_one() {
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let step = "total = (total + i * 7) % 1000003";
    let count = format!("while i < 1 / 0 {{\n{step}\ni = i + 1\n}}");
    gives_way("woven", &count, workers * 3);
    gives_way("while", &count, workers);
    for (name, body) in [
        ("range", step),
        (
            "list",
            "for i in items { total = (total + i * 7) % 1000003 }",
        ),
        ("call", "total = (total + fib(32)) % 1000003"),
        (
            "inner",
            &format!("for i in range(1000000000000) {{ {step} }}"),
        ),
    ] {
        let endless = format!("for i in range(1000000000000) {{ {body} }}");
        gives_way(name, &endless, workers);
    }
}

#[test]
fn a_program_that_ends_with_tasks_waiting_on_a_channel_names_them() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-waiting-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("main.kp"),
        "let ready = channel()\nfn waiter() {\n    let c = channel()\n    send(ready, true)\n    receive(c)\n}\nlet t = spawn(waiter)\nspawn(fn() {\n    send(ready, true)\n    receive(channel())\n})\nreceive(ready)\nreceive(ready)\nprint(\"top done\")\n",
    )
    .unwrap();
    for _ in 0..5 {
        assert_eq!(
            khipu(&["main.kp"], &dir),
            (
                0,
                "top done\n".to_string(),
                "warning: the program ended while 2 tasks were still waiting on a channel: waiter, anonymous\n".to_string()
            )
        );
    }
    std::fs::write(
        dir.join("main.kp"),
        "let ready = channel()\nfn waiter() {\n    send(ready, true)\n    receive(channel())\n}\nspawn(waiter)\nreceive(ready)\n",
    )
    .unwrap();
    assert_eq!(
        khipu(&["main.kp"], &dir).2,
        "warning: the program ended while 1 task was still waiting on a channel: waiter\n"
    );
    std::fs::write(
        dir.join("main.kp"),
        "fn work() {\n    while true {\n    }\n}\nfn waiter() {\n    receive(channel())\n}\nspawn(work)\nspawn(waiter)\n",
    )
    .unwrap();
    assert_eq!(
        khipu(&["main.kp"], &dir).2,
        "warning: the program ended while 1 task was still waiting on a channel: waiter\nwarning: the program ended while 1 task was still running: work\n"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn records_of_many_fields_in_another_order_are_compared_in_one_pass() {
    let dir = std::env::temp_dir().join(format!("khipu-equal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let record = |names: Vec<usize>| {
        let fields: Vec<_> = names.iter().map(|n| format!("\\\"f{n}\\\": {n}")).collect();
        format!("Json.parse(\"{{{}}}\")", fields.join(", "))
    };
    std::fs::write(
        dir.join("main.kp"),
        format!(
            "let a = {}\nlet b = {}\nlet same = true\nfor i in range(200) {{\n    same = same && a == b\n}}\nprint(same, a == {})\n",
            record((0..20000).collect()),
            record((0..20000).rev().collect()),
            record((1..20001).rev().collect()),
        ),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg("main.kp")
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let ended = (0..1200).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        child.try_wait().unwrap().is_some()
    });
    if !ended {
        child.kill().unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(ended, "comparing took more than two minutes");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "true false\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_program_whose_reader_has_gone_ends_quietly() {
    let dir = std::env::temp_dir().join(format!("khipu-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("many.kp"),
        "for i in range(100000) {\n    print(i)\n}\n",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg("many.kp")
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(out.status.code(), Some(141));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_failure_inside_khipu_exits_with_1_and_says_where() {
    let dir = std::env::temp_dir().join(format!("khipu-panic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("many.kp"),
        "fn many(done) {\n    for i in range(100000) {\n        print(i)\n    }\n    send(done, 1)\n}\nlet done = channel()\nspawn(many, done)\nreceive(done)\n",
    )
    .unwrap();
    let mut child = Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 0; exec \"$0\" many.kp >out"])
        .arg(env!("CARGO_BIN_EXE_khipu"))
        .current_dir(&dir)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let ended = (0..600).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        child.try_wait().unwrap().is_some()
    });
    if !ended {
        child.kill().unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(ended, "khipu was still running a minute after the panic");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("failed printing to stdout"), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn khipu_test_does_not_start_the_server_a_file_ends_in() {
    let dir = std::env::temp_dir().join(format!("khipu-test-serve-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("app.kp"),
        "fn hello(request) {\n    return Response.text(\"hi\")\n}\ntest \"sums\" {\n    assert_eq(1 + 1, 2)\n}\nHttp.serve(18765, hello)\n",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(["test", "app.kp"])
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let ended = (0..600).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        child.try_wait().unwrap().is_some()
    });
    if !ended {
        child.kill().unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(ended, "khipu test was still serving after a minute");
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed, 0 failed"));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not serving http on port 18765"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_task_drops_a_long_chain_of_records() {
    let dir = std::env::temp_dir().join(format!("khipu-task-chain-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("chain.kp"),
        "fn chain(n: number, done) {\n    let head = none\n    for i in range(n) {\n        head = { next: head }\n    }\n    head = none\n    send(done, n)\n}\nlet done = channel()\nspawn(chain, 200000, done)\nprint(receive(done))\n",
    )
    .unwrap();
    let (code, out, err) = khipu(&["chain.kp"], &dir);
    assert_eq!((code, out.as_str()), (0, "200000\n"), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_exit_in_a_request_waits_for_the_other_requests_and_not_for_its_own() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};
    let dir = std::env::temp_dir().join(format!("khipu-exit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let slow = TcpListener::bind("127.0.0.1:0").unwrap();
    let behind = slow.local_addr().unwrap().port();
    let through_a_task =
        "let done = channel()\n        spawn(fn() { Process.exit(3) })\n        receive(done)";
    for (leaves, other) in [
        ("Process.exit(3)", false),
        ("Process.exit(3)", true),
        (through_a_task, false),
    ] {
        let port = port::free_port();
        std::fs::write(
            dir.join("main.kp"),
            format!(
                "fn handle(request) {{\n    if request.path == \"/exit\" {{\n        {leaves}\n    }}\n    return Response.text(Http.get(\"http://127.0.0.1:{behind}/\").body)\n}}\nHttp.serve({port}, handle)\n"
            ),
        )
        .unwrap();
        let mut server = Command::new(env!("CARGO_BIN_EXE_khipu"))
            .arg("main.kp")
            .current_dir(&dir)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let get = |path: &str| {
            let mut stream = (0..500)
                .find_map(|_| {
                    TcpStream::connect(("127.0.0.1", port))
                        .inspect_err(|_| std::thread::sleep(Duration::from_millis(20)))
                        .ok()
                })
                .unwrap();
            write!(
                stream,
                "GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n"
            )
            .unwrap();
            stream
        };
        let waiting = other.then(|| {
            let client = get("/slow");
            let (upstream, _) = slow.accept().unwrap();
            (client, upstream)
        });
        let asked = Instant::now();
        let _leaving = get("/exit");
        if let Some((mut client, mut upstream)) = waiting {
            std::thread::sleep(Duration::from_millis(500));
            assert!(server.try_wait().unwrap().is_none());
            let _ = upstream.read(&mut [0; 1024]).unwrap();
            upstream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\nconnection: close\r\n\r\nlate")
                .unwrap();
            let mut answer = String::new();
            client.read_to_string(&mut answer).unwrap();
            assert!(answer.ends_with("late"), "{answer}");
        }
        let status = server.wait().unwrap();
        assert_eq!(status.code(), Some(3), "{leaves}");
        assert!(asked.elapsed() < Duration::from_secs(3), "{leaves}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_and_json_give_what_a_tool_can_read() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-json-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let parse = |text: &str| -> Vec<serde_json::Value> {
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    };

    std::fs::write(
        dir.join("typed.kp"),
        "print(\"ran\")\nlet total: number = \"x\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("fine.kp"), "print(\"ran\")\n").unwrap();
    std::fs::write(dir.join("loop.kp"), "fn f() {\n    break\n}\n").unwrap();
    assert_eq!(
        khipu(&["check", "fine.kp"], &dir),
        (0, String::new(), String::new())
    );
    let (code, out, err) = khipu(&["check", "typed.kp"], &dir);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(
        err.starts_with("error[K301]: 'total' should be number, got string\n --> typed.kp:2"),
        "{err}"
    );
    let (code, out, err) = khipu(&["check", "--json", "fine.kp", "typed.kp", "loop.kp"], &dir);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(
        parse(&err),
        [
            serde_json::json!({
                "kind": "type", "code": "K301", "message": "'total' should be number, got string", "file": "typed.kp",
                "line": 2, "column": 5, "width": 5, "source": "let total: number = \"x\"",
            }),
            serde_json::json!({
                "kind": "syntax", "code": "K105", "message": "'break' can only be used inside a loop", "file": "loop.kp",
                "line": 2, "column": 5, "width": 5, "source": "    break",
            }),
        ]
    );

    std::fs::write(
        dir.join("fails.kp"),
        "fn pick(xs: list<number>, i: number) -> number\n    example pick([1], 0) == 1\n{\n    return xs[i]\n}\ntest \"far\" {\n    pick([1, 2], 9)\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("runtime.kp"),
        "print(Process.args())\nprint([1][3])\n",
    )
    .unwrap();
    let (code, out, err) = khipu(&["--json", "runtime.kp", "word"], &dir);
    assert_eq!((code, out.as_str()), (1, "[\"word\"]\n"));
    assert_eq!(parse(&err)[0]["kind"], "runtime");
    assert_eq!(parse(&err)[0].get("locals"), None);
    std::fs::write(
        dir.join("locals.kp"),
        "for i in [4] {\n    print([1][i])\n}\n",
    )
    .unwrap();
    let (_, _, err) = khipu(&["--json", "locals.kp"], &dir);
    assert_eq!(
        parse(&err)[0]["locals"],
        serde_json::json!([{ "name": "i", "value": "4" }])
    );
    assert_eq!(parse(&err)[0].get("calls"), None);
    let (code, out, err) = khipu(&["test", "--json", "fails.kp"], &dir);
    assert_eq!((code, err.as_str()), (1, ""));
    let results = parse(&out);
    assert_eq!(
        results[0],
        serde_json::json!({ "file": "fails.kp", "test": "pick: pick([1], 0) == 1", "passed": true })
    );
    assert_eq!(results[1]["test"], "far");
    assert_eq!(results[1]["error"]["line"], 4);
    assert_eq!(
        results[1]["error"]["calls"],
        serde_json::json!([{ "function": "pick", "line": 7, "repeats": 0,
            "args": [{ "name": "xs", "value": "[1, 2]" }, { "name": "i", "value": "9" }] }])
    );
    assert_eq!(
        results[2],
        serde_json::json!({ "passed": 1, "failed": 1, "unimplemented": 0 })
    );

    let (code, _, err) = khipu(&["--json", "missing.kp"], &dir);
    assert_eq!(code, 1);
    assert_eq!(parse(&err)[0]["kind"], "error");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_lists_functions_without_a_body_as_unimplemented() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-unwritten-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("spec.kp"),
        "fn half(n: number) -> number\n    requires n > 0\n    ensures result * 2 == n\n    example half(4) == 2\n\nfn quarter(n: number) -> number\n    example quarter(8) == 2\n{\n    return half(half(n))\n}\n\nstruct Box {\n    side: number\n\n    fn area(self) -> number\n        ensures result >= 0\n}\n\nfn one() -> number\n    example one() == 1\n{\n    return 1\n}\n",
    )
    .unwrap();
    assert_eq!(
        khipu(&["check", "spec.kp"], &dir),
        (0, String::new(), String::new())
    );
    assert_eq!(
        khipu(&["test", "spec.kp"], &dir),
        (
            0,
            "spec.kp\n  ○ half is unimplemented\n  ○ Box.area is unimplemented\n  ○ half: half(4) == 2, which needs half\n  ○ quarter: quarter(8) == 2, which needs half\n  ✓ one: one() == 1\n\n1 passed, 0 failed, 2 unimplemented\n".to_string(),
            String::new()
        )
    );
    let (code, out, _) = khipu(&["test", "--json", "spec.kp"], &dir);
    let lines: Vec<serde_json::Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(code, 0);
    assert_eq!(
        lines[1],
        serde_json::json!({ "file": "spec.kp", "function": "Box.area", "line": 15, "unimplemented": true })
    );
    assert_eq!(
        lines[3],
        serde_json::json!({ "file": "spec.kp", "test": "quarter: quarter(8) == 2", "passed": null, "needs": "half" })
    );
    assert_eq!(
        lines[5],
        serde_json::json!({ "passed": 1, "failed": 0, "unimplemented": 2 })
    );
    std::fs::write(
        dir.join("broken.kp"),
        "fn half(n: number) -> number\n    requires n > 0\n    example half(0) == 0\ntest \"says so\" {\n    assert(false, \"it has no body yet\")\n}\n",
    )
    .unwrap();
    let (code, out, _) = khipu(&["test", "broken.kp"], &dir);
    assert_eq!(code, 1);
    assert!(
        out.ends_with("0 passed, 2 failed, 1 unimplemented\n"),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_test_can_say_which_error_it_must_stop_with() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-fails-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("a.kp"),
        concat!(
            "fn at(xs: list<number>, i: number) -> number {\n    return xs[i]\n}\n",
            "fn later(n: number) -> number\n    requires n > 0\n",
            "test \"right\" fails \"index 5 is out\" {\n    at([1], 5)\n}\n",
            "test \"none\" fails \"out of range\" {\n    at([1], 0)\n}\n",
            "test \"other\" fails \"out of range\" {\n    assert_eq(1, 2)\n}\n",
            "test \"typo\" fails \"not defined\" {\n    att([1], 5)\n}\n",
            "test \"type\" fails \"should be list\" {\n    at(1, 5)\n}\n",
            "test \"unwritten\" fails \"has no body\" {\n    later(1)\n}\n",
        ),
    )
    .unwrap();
    let (code, out, err) = khipu(&["test", "a.kp"], &dir);
    assert_eq!(code, 1);
    assert_eq!(
        out,
        "a.kp\n  ○ later is unimplemented\n  ✓ right\n  ✗ none\n  ✗ other\n  ✗ typo\n  ✗ type\n  ○ unwritten, which needs later\n\n1 passed, 4 failed, 1 unimplemented\n"
    );
    let errors: Vec<_> = err.trim().split("\n\n").collect();
    assert_eq!(errors.len(), 4, "{err}");
    assert!(errors[0].starts_with(
        "error[K507]: the test should fail with \"out of range\", but it ended without an error\n --> a.kp:9\n"
    ));
    assert!(errors[1].starts_with("error[K503]: expected 2, got 1\n  --> a.kp:13\n"));
    assert!(errors[1].ends_with("\n   = the test should fail with \"out of range\""));
    assert!(errors[2].starts_with("error[K201]: 'att' is not defined"));
    assert!(errors[3].starts_with("error[K302]: "));
    assert!(!errors[2].contains("should fail") && !errors[3].contains("should fail"));

    let (_, out, _) = khipu(&["test", "--json", "a.kp"], &dir);
    let lines: Vec<serde_json::Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines[1]["passed"], true);
    assert_eq!(lines[2].get("expected"), None);
    assert_eq!(lines[3]["expected"], "out of range");
    assert_eq!(lines[3]["error"]["code"], "K503");

    for (text, message) in [
        (
            "fails {",
            "expected part of an error after 'fails', got '{'",
        ),
        (
            "fails \"\" {",
            "expected part of an error after 'fails', got \"\"",
        ),
        ("fail \"x\" {", "expected '{', got 'fail'"),
    ] {
        std::fs::write(dir.join("b.kp"), format!("test \"a\" {text}\n}}\n")).unwrap();
        let (_, _, err) = khipu(&["test", "b.kp"], &dir);
        assert!(
            err.starts_with(&format!("error[K103]: {message}\n")),
            "{err}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_waits_for_the_tasks_a_test_spawned() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-waits-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("a.kp"),
        concat!(
            "fn late(turns: number, i: number) {\n    let n = 0\n    while n < turns {\n        n = n + 1\n    }\n    print([1][i])\n}\n",
            "fn stuck(c: channel) {\n    receive(c)\n}\n",
            "fn busy() {\n    while true {\n    }\n}\n",
            "test \"after its end\" {\n    spawn(late, 30000000, 5)\n}\n",
            "test \"while it waits\" {\n    spawn(busy)\n    spawn(late, 5000000, 6)\n    receive(channel())\n}\n",
            "test \"as it should\" fails \"index 7 is out of range\" {\n    spawn(late, 5000000, 7)\n}\n",
            "test \"waiting\" {\n    spawn(stuck, channel())\n}\n",
            "test \"running\" {\n    spawn(busy)\n}\n",
            "test \"both\" {\n    spawn(busy)\n    spawn(late, 30000000, 8)\n}\n",
            "test \"no tasks\" {\n}\n",
        ),
    )
    .unwrap();
    let (code, out, err) = khipu(&["test", "a.kp"], &dir);
    assert_eq!(code, 1);
    assert_eq!(
        out,
        "a.kp\n  ✗ after its end\n  ✗ while it waits\n  ✓ as it should\n  ✓ waiting\n  ✓ running\n  ✗ both\n  ✓ no tasks\n\n4 passed, 3 failed\n"
    );
    let first =
        "error[K401]: in a spawned task: index 5 is out of range, the length is 1\n --> a.kp:6\n";
    assert!(err.starts_with(first), "{err}");
    assert!(
        err.contains("\nerror[K401]: in a spawned task: index 6 is out of range"),
        "{err}"
    );
    assert!(
        err.contains(concat!(
            "\nwarning: the test 'waiting' ended while 1 task was still waiting on a channel: stuck\n",
            "warning: the test 'running' ended while 1 task was still running: busy\n",
            "error[K401]: in a spawned task: index 8 is out of range",
        )),
        "{err}"
    );
    assert_eq!(err.matches("warning: ").count(), 2, "{err}");
    assert!(
        !err.contains("deadlock") && !err.contains("index 7"),
        "{err}"
    );

    std::fs::write(
        dir.join("b.kp"),
        concat!(
            "fn hello(request) {\n    return Response.text(\"hi\")\n}\n",
            "fn serve() {\n    Http.serve(18767, hello)\n}\n",
            "test \"serves\" {\n    spawn(serve)\n    let n = 0\n    while n < 300000000 {\n        n = n + 1\n    }\n",
            "    assert_eq(Http.get(\"http://localhost:18767/\").body, \"hi\")\n}\n",
        ),
    )
    .unwrap();
    let (code, _, err) = khipu(&["test", "b.kp"], &dir);
    assert_eq!((code, err.as_str()), (0, ""));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_calls_functions_with_contracts_with_random_inputs() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-random-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("random.kp"),
        "fn cap(n: number) -> number\n    ensures result < 30\n{\n    return n\n}\n\nfn square(n: number) -> number\n    ensures result >= 0\n{\n    return n * n\n}\n\nfn say(n: number)\n    requires n > 0\n{\n    print(n)\n}\n\nfn count_up(n: number) -> number\n    requires n >= 0 && n < 4000000000\n{\n    let i = 0\n    while i < n {\n        i = i + 1\n    }\n    return i\n}\n",
    )
    .unwrap();
    let first = khipu(&["test", "random.kp"], &dir);
    assert_eq!(
        first,
        (
            1,
            "random.kp\n  ✗ cap: cap(30)\n  ✓ square: 1000 random calls\n  - say: no random calls, it uses print\n  - count_up: calls run too long to test, such as count_up(657645307)\n\n1 passed, 1 failed\n".to_string(),
            "error[K502]: cap ensures result < 30, but it returned 30\n --> random.kp:4\n  |\n4 |     return n\n  |     ^^^^^^^^\n  = with result = 30\n  = in cap(n = 30)\n\n".to_string()
        )
    );
    assert_eq!(khipu(&["test", "random.kp"], &dir), first);
    let (code, out, err) = khipu(&["test", "--json", "random.kp"], &dir);
    assert_eq!((code, err.as_str()), (1, ""));
    let lines: Vec<serde_json::Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines[0]["call"], "cap(30)");
    assert_eq!(lines[0]["passed"], false);
    assert_eq!(lines[0]["error"]["line"], 4);
    assert_eq!(
        lines[1..],
        [
            serde_json::json!({ "file": "random.kp", "function": "square", "passed": true, "calls": 1000 }),
            serde_json::json!({ "file": "random.kp", "function": "say", "passed": null, "skipped": "it uses print" }),
            serde_json::json!({ "file": "random.kp", "function": "count_up", "passed": null, "skipped": "calls run too long to test", "call": "count_up(657645307)" }),
            serde_json::json!({ "passed": 1, "failed": 1, "unimplemented": 0 }),
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn check_lists_every_error_and_every_hole() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-holes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("holes.kp"),
        "fn half(n: number) -> number\n    requires n > 0\n{\n    return ?\n}\n\ntest \"half\" {\n    assert_eq(half(4), 2)\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("wrong.kp"),
        "let a: number = \"x\"\nlet b = ?\nlet c = missing\n",
    )
    .unwrap();
    let hole = "hole: this should be number\n --> holes.kp:4\n  |\n4 |     return ?\n  |            ^\n  = half requires n > 0\n  = in scope: n: number\n";
    assert_eq!(
        khipu(&["check", "holes.kp"], &dir),
        (0, String::new(), hole.to_string())
    );
    assert_eq!(
        khipu(&["test", "holes.kp"], &dir),
        (
            0,
            "holes.kp\n  ○ half, which needs the '?' on line 4\n  ○ half: random calls, which needs the '?' on line 4\n\n0 passed, 0 failed\n".to_string(),
            String::new()
        )
    );
    let (code, out, err) = khipu(&["check", "--json", "wrong.kp"], &dir);
    assert_eq!((code, out.as_str()), (1, ""));
    let lines: Vec<serde_json::Value> = err
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let brief: Vec<_> = lines
        .iter()
        .map(|line| {
            (
                line["kind"].as_str().unwrap(),
                line["line"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(brief, [("type", 1), ("type", 3), ("hole", 2)]);
    assert_eq!(lines[2]["expected"], "any");
    assert_eq!(
        lines[2]["names"],
        serde_json::json!([{ "name": "a", "type": "number" }])
    );
    assert_eq!(lines[2]["contracts"], serde_json::json!([]));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn errors_carry_a_code_that_explain_knows_and_an_edit_when_the_fix_is_certain() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-codes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.kp"), "total = 5\nprint(missing)\n").unwrap();
    let (code, _, err) = khipu(&["check", "--json", "main.kp"], &dir);
    assert_eq!(code, 1);
    let lines: Vec<serde_json::Value> = err
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines[0]["code"], "K201");
    assert_eq!(
        lines[0]["edit"],
        serde_json::json!({ "column": 1, "width": 0, "text": "let " })
    );
    assert_eq!(lines[1]["code"], "K201");
    assert_eq!(lines[1].get("edit"), None);

    let (code, out, err) = khipu(&["explain", "k201"], &dir);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        out.starts_with("K201: a name that is not defined\n\n"),
        "{out}"
    );
    assert!(out.contains("\n    total = 5\n"), "{out}");
    assert!(out.contains("\n    let total = 5\n"), "{out}");
    assert!(!out.contains("```"), "{out}");
    let (code, out, _) = khipu(&["explain"], &dir);
    assert_eq!(code, 0);
    assert!(out.lines().count() > 50, "{out}");
    let (_, out, _) = khipu(&["explain", "--json", "K201"], &dir);
    let line: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(line["title"], "a name that is not defined");
    assert_eq!(
        khipu(&["explain", "K999"], &dir),
        (
            1,
            String::new(),
            "error: no error code 'K999'; run khipu explain for the list\n".to_string()
        )
    );
    assert_eq!(khipu(&["explain", "K1", "K2"], &dir).0, 2);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn api_lists_signatures_contracts_and_examples_without_bodies() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-api-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (code, out, _) = khipu(&["api", "Json"], &dir);
    assert_eq!(
        (code, out.as_str()),
        (
            0,
            "struct Json {\n    fn parse(text: string) -> any\n        example Json.parse(\"{\\\"a\\\": 1}\").a == 1\n    fn stringify(value: any) -> string\n        example Json.stringify([1, 2]) == \"[1,2]\"\n}\n"
        )
    );
    let (code, out, _) = khipu(&["api"], &dir);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("fn print(values: any...)\n\nfn len("),
        "{out}"
    );
    assert!(
        out.contains("fn string.len(self: string) -> number\n    example \"abc\".len() == 3\n")
    );

    std::fs::write(
        dir.join("shapes.kp"),
        "fn area(w: number, h: number) -> number\n    requires w >= 0\n{\n    return w * h\n}\nprint(area(1, 2))\n",
    )
    .unwrap();
    assert_eq!(
        khipu(&["api", "shapes.kp"], &dir),
        (
            0,
            "fn area(w: number, h: number) -> number\n    requires w >= 0\n".to_string(),
            String::new()
        )
    );
    let (code, out, err) = khipu(&["api", "shapes.kp", "volume"], &dir);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (1, "", "error: no 'volume' in shapes.kp; it has area\n")
    );
    let (code, out, _) = khipu(&["--json", "api", "shapes.kp"], &dir);
    assert_eq!(code, 0);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(out.trim()).unwrap(),
        serde_json::json!({ "name": "area", "text": "fn area(w: number, h: number) -> number\n    requires w >= 0" })
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_program_reaches_only_what_allow_gives() {
    use std::io::{Read, Write};
    let dir = std::env::temp_dir().join(format!("khipu-allow-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("secret"), "x").unwrap();
    std::fs::write(dir.join("data/in"), "fine").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = [0; 1024];
            let read = stream.read(&mut request).unwrap();
            let answer = if request[..read].starts_with(b"GET /away") {
                format!("302 Found\r\nlocation: http://localhost:{port}/")
            } else {
                "200 OK".to_string()
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {answer}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            );
        }
    });
    let run = |allow: &str, line: &str| {
        std::fs::write(dir.join("p.kp"), line).unwrap();
        khipu(&["--allow", allow, "p.kp"], &dir)
    };
    let site = format!("http://127.0.0.1:{port}");
    let here = format!("net=127.0.0.1:{port}");
    let outside = dir.join("secret").display().to_string();

    for (allow, line, refused) in [
        ("file=data", "File.read(\"secret\")", "file=secret"),
        ("file=data", "File.read_bytes(\"secret\")", "file=secret"),
        ("file=data", "File.write(\"new\", \"\")", "file=new"),
        ("file=data", "File.append(\"new\", \"\")", "file=new"),
        (
            "file=data",
            "File.write_bytes(\"new\", bytes([1]))",
            "file=new",
        ),
        ("file=data", "File.exists(\"secret\")", "file=secret"),
        ("file=data", "File.delete(\"secret\")", "file=secret"),
        ("file=data", "File.list(\".\")", "file=."),
        (
            "file=data",
            "File.read(\"data/../secret\")",
            "file=data/../secret",
        ),
        ("file=data", "Sqlite.connect(\"new.db\")", "file=new.db"),
        ("none", "Process.env(\"HOME\")", "env=HOME"),
        (
            "net=localhost",
            "Http.serve(8099, fn(r: Request) -> Response { return Response.text(\"\") })",
            "serve=8099",
        ),
        (
            "serve=8099",
            "Http.serve_tls(8099, \"secret\", \"secret\", fn(r: Request) -> Response { return Response.text(\"\") })",
            "file=secret",
        ),
        (
            "file=data",
            "Http.get(\"http://localhost:1/\")",
            "net=localhost:1",
        ),
        (
            "net=example.com",
            "Http.get(\"http://example.com@localhost:1/\")",
            "net=localhost:1",
        ),
        (
            "file=data",
            "Http.websocket(\"wss://localhost/\")",
            "net=localhost:443",
        ),
        (
            "file=data",
            "Postgres.connect(\"postgres://ada@localhost/db\")",
            "net=localhost:5432",
        ),
        (
            "file=data",
            "Redis.connect(\"redis://localhost\")",
            "net=localhost:6379",
        ),
    ] {
        let (code, out, err) = run(allow, line);
        assert_eq!((code, out.as_str()), (1, ""), "{line}: {err}");
        assert!(
            err.starts_with(&format!(
                "error[K804]: the program was not given {refused}, --allow gives {allow}\n"
            )),
            "{line}: {err}"
        );
    }
    let (code, _, err) = run(
        "file=data",
        "let done = channel()\nspawn(fn() { File.read(\"secret\") })\nreceive(done)",
    );
    assert_eq!(code, 1);
    assert!(
        err.starts_with("error[K804]: in a spawned task: the program was not given file=secret"),
        "{err}"
    );
    for line in [
        format!("Http.get(\"{site}/away\")"),
        format!("Http.request_with(\"GET\", \"{site}/away\", {{}})"),
        format!("Http.client({{ base: \"{site}\", retries: 2 }}).get(\"/away\")"),
    ] {
        let (code, _, err) = run(&here, &line);
        assert_eq!(code, 1, "{line}");
        assert!(
            err.contains(&format!("was not given net=localhost:{port}, ")),
            "{line}: {err}"
        );
    }

    for (allow, line) in [
        (
            here.as_str(),
            format!("print(Http.get(\"{site}/\").status)"),
        ),
        (
            "net=127.0.0.1,net=localhost",
            format!("print(Http.get(\"{site}/away\").status)"),
        ),
    ] {
        assert_eq!(
            run(allow, &line),
            (0, "200\n".to_string(), String::new()),
            "{line}"
        );
    }
    let (code, out, err) = run(
        "file=data,env=KHIPU_NO_SUCH_NAME",
        "File.write(\"data/new\", File.read(\"data/in\"))\nprint(File.read(\"data/new\"))\nprint(Process.env(\"KHIPU_NO_SUCH_NAME\"))\nlet db = Sqlite.connect(\"data/a.db\")\ndb.execute(\"create table t (n int)\", [])\nprint(Sqlite.connect(\":memory:\").query(\"select 1 as n\", []).len())",
    );
    assert_eq!((code, out.as_str()), (0, "fine\nnone\n1\n"), "{err}");

    for sql in [
        format!("attach '{outside}.db' as other"),
        format!("vacuum into '{outside}.db'"),
        format!("attach 'file:{outside}.db' as other"),
    ] {
        let (code, _, err) = run(
            "file=data",
            &format!("Sqlite.connect(\"data/a.db\").execute(\"{sql}\", [])"),
        );
        assert_eq!(code, 1, "{sql}");
        assert!(err.contains("too many attached databases"), "{sql}: {err}");
    }
    let (code, _, _) = run(
        "file=.",
        &format!(
            "Sqlite.connect(\"file:{outside}.db?mode=rwc\").execute(\"create table t (n int)\", [])"
        ),
    );
    assert_eq!(code, 1);
    let _ = run(
        "file=.",
        "Sqlite.connect(\"file:../khipu-allow-escaped.db\")",
    );
    assert!(!dir.join("../khipu-allow-escaped.db").exists());
    assert!(!dir.join("secret.db").exists());

    let named = |name: &str| format!("pragma {name} = '{}'", dir.display());
    for sql in [
        named("temp_store_directory"),
        named("data_store_directory"),
        named("Temp_Store_DIRECTORY"),
        named("'temp_store_directory'"),
        named("\\\"temp_store_directory\\\""),
        named("[temp_store_directory]"),
        named("`temp_store_directory`"),
        named("main.temp_store_directory"),
        named("temp.[TEMP_store_directory]"),
        named("/* a */ main /* b */ . /* c */ temp_store_directory /* d */"),
        format!("/**/{}", named("temp_store_directory")),
        format!("explain {}", named("temp_store_directory")),
        format!("explain query plan {}", named("temp_store_directory")),
        format!("pragma temp_store_directory('{}')", dir.display()),
    ] {
        let (code, _, err) = run(
            "none",
            &format!("Sqlite.connect(\":memory:\").query(\"{sql}\", [])"),
        );
        assert!(code == 1 && err.contains("not authorized"), "{sql}: {err}");
    }
    let (code, _, err) = run(
        "none",
        "Sqlite.connect(\":memory:\").query(\"select * from pragma_temp_store_directory('/')\", [])",
    );
    assert!(code == 1 && err.contains("no such table"), "{err}");

    #[cfg(target_os = "macos")]
    for place in [dir.join("lock").display().to_string(), ":auto:".to_string()] {
        let (code, _, err) = run(
            "file=data",
            &format!(
                "Sqlite.connect(\"data/a.db\").query(\"pragma Lock_Proxy_File = '{place}'\", [])"
            ),
        );
        assert!(code == 1 && err.contains("not authorized"), "{err}");
        assert!(!dir.join("lock").exists() && !dir.join("data/.a.db-conch").exists());
    }

    let made = "let db = Sqlite.connect(\"data/bad.db\")\n\
        db.execute(\"create table abcd (n int)\", [])\n\
        db.execute(\"create view v as select n from abcd\", [])\n\
        db.execute(\"create table t (n int)\", [])\n\
        db.execute(\"create trigger g after insert on t begin insert into abcd values (new.n); end\", [])\n";
    assert_eq!(run("file=data", made).0, 0);
    let mut bytes = std::fs::read(dir.join("data/bad.db")).unwrap();
    for at in 0..bytes.len() - 4 {
        if &bytes[at..at + 4] == b"abcd" {
            bytes[at..at + 4].copy_from_slice(b"ab\xff\xfe");
        }
    }
    std::fs::write(dir.join("data/bad.db"), bytes).unwrap();
    let used = "let db = Sqlite.connect(\"data/bad.db\")\n\
        db.execute(\"insert into t values (7)\", [])\n\
        print(db.query(\"select n from v\", []))\n";
    assert_eq!(
        run("file=data", used),
        (0, "[{n: 7}]\n".to_string(), String::new())
    );

    #[cfg(unix)]
    {
        let link = |to: &str, name: &str| {
            std::os::unix::fs::symlink(to, dir.join("data").join(name)).unwrap();
        };
        std::fs::write(dir.join("kept.db"), "").unwrap();
        link("../new.db", "to-nothing");
        link("../kept.db", "to-kept");
        link(".", "self");
        let many = format!("data/{}to-kept", "self/".repeat(40));
        for path in ["data/to-nothing/", &many] {
            let (code, _, err) = run(
                "file=data",
                &format!("Sqlite.connect(\"{path}\").execute(\"create table t (n int)\", [])"),
            );
            assert_eq!(code, 1, "{path}");
            assert!(err.contains(&format!("was not given file={path}")), "{err}");
        }
        assert!(!dir.join("new.db").exists());
        assert_eq!(std::fs::read(dir.join("kept.db")).unwrap(), b"");
        let (code, _, err) = run(
            "file=data/later/still",
            "File.write(\"data/later/still/x\", \"\")",
        );
        assert!(code == 1 && err.contains("it does not exist"), "{err}");
    }

    std::fs::write(dir.join("p.kp"), "test \"t\" { File.read(\"secret\") }").unwrap();
    for args in [
        ["test", "--allow", "none", "p.kp"],
        ["--allow", "none", "test", "p.kp"],
    ] {
        let (code, out, err) = khipu(&args, &dir);
        assert_eq!(code, 1);
        assert!(format!("{out}{err}").contains("K804"), "{out}{err}");
    }
    assert_eq!(khipu(&["test", "p.kp"], &dir).0, 0);
    let (code, _, err) = khipu(&["--allow", "disk", "p.kp"], &dir);
    assert_eq!(code, 2);
    assert!(err.contains("got 'disk'"), "{err}");
    assert_eq!(khipu(&["--allow"], &dir).0, 2);

    std::fs::remove_dir_all(&dir).unwrap();
}

struct Recorded {
    dir: std::path::PathBuf,
}

impl Recorded {
    fn new(name: &str) -> Recorded {
        let dir = std::env::temp_dir().join(format!("khipu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("here")).unwrap();
        std::fs::create_dir_all(dir.join("away")).unwrap();
        Recorded { dir }
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir.join("here").join(name), text).unwrap();
    }

    fn record(&self, program: &str) -> (i32, String, String) {
        self.write("main.kp", program);
        khipu(
            &["--record", "../run.tape", "main.kp", "one", "two"],
            &self.dir.join("here"),
        )
    }

    fn replay(&self) -> (i32, String, String) {
        khipu(&["replay", "../run.tape"], &self.dir.join("away"))
    }

    fn twice(&self, program: &str) -> (i32, String, String) {
        let first = self.record(program);
        std::fs::rename(self.dir.join("here"), self.dir.join("gone")).unwrap();
        assert_eq!(self.replay(), first, "{program}");
        assert_eq!(self.replay(), first, "{program}");
        let left = std::fs::read_dir(self.dir.join("away")).unwrap().count();
        assert_eq!(left, 0, "a replay wrote a file");
        std::fs::rename(self.dir.join("gone"), self.dir.join("here")).unwrap();
        first
    }
}

impl Drop for Recorded {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn the_local_zone_is_the_one_tz_names() {
    let dir = std::env::temp_dir().join(format!("khipu-zone-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("main.kp"),
        "let t = Time.date(2026, 7, 1).local()\nprint(t.zone, t.add_days(1).iso(), t.format(\"z\"))",
    )
    .unwrap();
    let local = |tz: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_khipu"))
            .args(["--allow", "none", "main.kp"])
            .env("TZ", tz)
            .current_dir(&dir)
            .output()
            .unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    assert_eq!(local(""), "UTC 2026-07-02T00:00:00Z UTC\n");
    assert_eq!(
        local("AAA3BBB,M3.2.0,M11.1.0"),
        "local 2026-07-01T22:00:00-02:00 BBB\n"
    );
    assert!(
        local("Nowhere/Town").starts_with(
            "error[K803]: the environment variable TZ names no time zone, it is 'Nowhere/Town'\n --> main.kp:1"
        ),
        "{}",
        local("Nowhere/Town")
    );
    if std::path::Path::new("/usr/share/zoneinfo/Asia/Tokyo").exists() {
        let tokyo = "Asia/Tokyo 2026-07-02T09:00:00+09:00 JST\n";
        assert_eq!(local("Asia/Tokyo"), tokyo);
        assert_eq!(local(":/usr/share/zoneinfo/Asia/Tokyo"), tokyo);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_replay_knows_the_zones_the_program_looked_up() {
    let tape = Recorded::new("zones");
    let (code, out, err) = tape.twice(
        "let t = Time.date(2026, 7, 1)\nprint(t.local().iso())\nprint(t.in_zone(\"Europe/Zurich\").format(\"HH z\"))\nprint(t.in_zone(\"Nowhere\"))",
    );
    assert_eq!(code, 1);
    assert!(err.contains("no time zone 'Nowhere'"), "{out}{err}");
}

#[test]
fn a_replay_waits_for_no_clock_and_tells_the_same_time() {
    let tape = Recorded::new("time");
    let started = std::time::Instant::now();
    let (code, out, err) = tape.twice(
        "let beat = Time.every(0.05)\nlet done = channel()\nfn nap(n: number) {\n    Time.sleep(n / 10)\n    send(done, n)\n}\nspawn(nap, 2)\nspawn(nap, 1)\nprint(receive(done), receive(done), receive(beat))\nselect {\n    receive(done) => print(\"got one\")\n    receive(Time.after(2)) => print(\"gave up\")\n}\nclose(beat)\nprint(Time.now(), Time.clock(), Time.measure(fn() { Time.sleep(0.01) }))",
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("1 2 1\ngave up\nTime {"), "{out}");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(6),
        "a replay slept"
    );
}

#[test]
fn a_replay_gives_the_program_what_it_was_given() {
    let tape = Recorded::new("replay");
    tape.write("lib.kp", "fn double(n: number) -> number { return n * 2 }");
    let (code, out, err) = tape.twice(
        "import { double } from \"./lib.kp\"\nFile.write(\"made\", \"é\")\nprint(File.read(\"made\"), double(4), Process.args(), Math.random(), Process.now())\nlet db = Sqlite.connect(\"x.db\")\ndb.execute(\"create table t (n real, s text)\", [])\ndb.execute(\"insert into t values ($1, $2)\", [0.1, none])\nprint(db.query(\"select * from t\", []), Sqlite.connect(\":memory:\").query(\"select 1 as n\", []))\nLog.info(\"hi\", { a: 1 })\nprint(input(\"name? \"))\nprint(File.read(\"gone\"))",
    );
    assert_eq!(code, 1);
    assert!(out.starts_with("é 8 [\"one\", \"two\"] 0."), "{out}");
    assert!(
        out.contains("[{n: 0.1, s: none}] [{n: 1}]\nname? none\n"),
        "{out}"
    );
    assert!(
        err.contains("error[K801]: cannot read gone: it does not exist\n  --> main.kp:10"),
        "{err}"
    );

    for (program, code) in [
        ("print(1)\nProcess.exit(7)", 7),
        ("let c = channel()\nspawn(fn() { print(1) })\nreceive(c)", 1),
        (
            "fn stuck(c: any) { receive(c) }\nspawn(stuck, channel())\nprint(1)",
            0,
        ),
        ("import { gone } from \"./gone.kp\"", 1),
    ] {
        assert_eq!(tape.twice(program).0, code, "{program}");
    }
}

#[test]
fn a_replay_runs_the_tasks_in_the_order_they_ran() {
    let tape = Recorded::new("replay-tasks");
    let program = "let results = channel()\nlet other = channel()\nfn work(id: number, out: any) {\n    let i = 0\n    while i < 10 {\n        let n = Math.random()\n        if n < 0.05 { print(\"low\", id, n) }\n        send(out, { id: id, n: n })\n        i = i + 1\n    }\n    assert(Math.random() > 0.02, \"unlucky ${id}\")\n}\nlet t = 0\nwhile t < 20 {\n    if t % 2 == 0 { spawn(work, t, results) } else { spawn(work, t, other) }\n    t = t + 1\n}\nlet seen = 0\nlet order = []\nwhile seen < 200 {\n    select {\n        a = receive(results) => push(order, a.id)\n        b = receive(other) => push(order, b.id)\n    }\n    seen = seen + 1\n}\nprint(order)";
    for _ in 0..10 {
        tape.twice(program);
    }
}

#[test]
fn a_replay_runs_the_same_when_long_loops_gave_way() {
    let tape = Recorded::new("replay-loops");
    let workers = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let program = format!(
        "let results = channel()
fn fib(n: number) -> number {{
    if n < 2 {{
        return n
    }}
    return fib(n - 1) + fib(n - 2)
}}
fn work(id: number) {{
    for step in range(3) {{
        let total = Math.random()
        if id % 2 == 0 {{
            for i in range(10000000) {{
                total = total + i % 3
            }}
        }} else {{
            for _ in range(2) {{
                total = total + fib(29)
            }}
        }}
        send(results, [id, step, total])
    }}
}}
for id in range({workers} * 2) {{
    spawn(work, id)
}}
for _ in range({workers} * 6) {{
    print(receive(results))
}}"
    );
    assert_eq!(tape.twice(&program).0, 0);
}

#[cfg(unix)]
#[test]
fn a_replayed_server_answers_the_requests_it_had() {
    use std::io::{Read, Write};
    let tape = Recorded::new("replay-server");
    let port = port::free_port();
    tape.write(
        "main.kp",
        &format!(
            "let count = 0\nfn handle(r: Request) -> Response {{\n    count = count + 1\n    print(r.path, r.ip, count, r.body)\n    if r.path == \"/fail\" {{ return Response.text(\"${{[1][count + 9]}}\") }}\n    if r.path == \"/ws\" {{\n        return Response.websocket(fn(socket: any) {{\n            let m = receive(socket)\n            print(\"heard\", m)\n            send(socket, m)\n        }})\n    }}\n    let done = channel()\n    spawn(fn() {{ send(done, Math.random()) }})\n    print(receive(done))\n    return Response.text(\"ok\")\n}}\nHttp.serve({port}, handle)\nprint(\"after\")"
        ),
    );
    let server = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(["--record", "../run.tape", "main.kp"])
        .current_dir(tape.dir.join("here"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let get = |path: &str| {
        let mut stream = (0..200)
            .find_map(|_| {
                std::net::TcpStream::connect(("127.0.0.1", port))
                    .inspect_err(|_| std::thread::sleep(std::time::Duration::from_millis(20)))
                    .ok()
            })
            .unwrap();
        write!(
            stream,
            "POST {path} HTTP/1.1\r\nhost: x\r\ncontent-length: 2\r\nconnection: close\r\n\r\nhi"
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    std::thread::scope(|scope| {
        for path in ["/a", "/b", "/c", "/d"] {
            scope.spawn(move || {
                let answer = get(path);
                assert!(answer.ends_with("ok"), "{answer}");
            });
        }
    });
    assert!(get("/fail").starts_with("HTTP/1.1 500"));
    std::fs::write(
        tape.dir.join("away.kp"),
        format!("let s = Http.websocket(\"ws://127.0.0.1:{port}/ws\")\nsend(s, \"one\")\nprint(receive(s), receive(s))"),
    )
    .unwrap();
    let client = khipu(&["--record", "client.tape", "away.kp"], &tape.dir);
    assert_eq!(client, (0, "one none\n".to_string(), String::new()));
    let kill = |signal: &str| {
        Command::new("kill")
            .args([signal, &server.id().to_string()])
            .status()
            .unwrap()
    };
    kill("-INT");
    let first = server.wait_with_output().unwrap();
    let first = (
        first.status.code().unwrap(),
        String::from_utf8(first.stdout).unwrap(),
        String::from_utf8(first.stderr).unwrap(),
    );
    assert!(first.1.contains("\nheard one\n") && first.1.ends_with("after\n"));
    assert!(first.2.contains("\"code\":\"K401\""), "{}", first.2);
    for _ in 0..5 {
        assert_eq!(tape.replay(), first);
    }
    assert_eq!(khipu(&["replay", "client.tape"], &tape.dir), client);
}

#[test]
fn a_recording_is_refused_when_it_is_not_one_and_stops_where_it_was_cut() {
    let tape = Recorded::new("replay-cut");
    let (_, out, _) = tape.record("print(1)\nprint(2)\nprint(3)");
    assert_eq!(out, "1\n2\n3\n");
    let place = tape.dir.join("run.tape");
    let text = std::fs::read_to_string(&place).unwrap();
    std::fs::write(&place, &text[..text.rfind("print").unwrap()]).unwrap();
    let (code, out, err) = tape.replay();
    assert_eq!((code, out.as_str()), (0, "1\n2\n"));
    assert_eq!(
        err,
        "the recording ends here, while the program was still running\n"
    );
    std::fs::write(
        &place,
        text.replace("\"did\":\"print\"", "\"did\":\"now#\""),
    )
    .unwrap();
    assert!(
        tape.replay()
            .2
            .starts_with("error[K000]: internal error: the replay came to print")
    );
    std::fs::write(&place, "notes").unwrap();
    assert_eq!(
        tape.replay().2,
        "error: ../run.tape is not a recording made with khipu --record\n"
    );
    assert_eq!(
        tape.record("print(1)").2,
        "error: cannot record to ../run.tape: it holds something else than a recording\n"
    );
    assert_eq!(std::fs::read_to_string(&place).unwrap(), "notes");
    for args in [
        vec!["--record"],
        vec!["--record", "x", "test", "main.kp"],
        vec!["replay"],
    ] {
        assert_eq!(khipu(&args, &tape.dir).0, 2, "{args:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_handler_from_a_module_that_never_names_request_is_given_one() {
    use std::io::{Read, Write};
    let port = port::free_port();
    let dir = std::env::temp_dir().join(format!("khipu-handler-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("m.kp"),
        "fn echo(r) { return Response.text(r.json().word.upper()) }",
    )
    .unwrap();
    std::fs::write(
        dir.join("main.kp"),
        format!("import {{ echo }} from \"m.kp\"\nHttp.serve({port}, echo)"),
    )
    .unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg("main.kp")
        .current_dir(&dir)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let stream = (0..500).find_map(|_| {
        std::net::TcpStream::connect(("127.0.0.1", port))
            .inspect_err(|_| std::thread::sleep(std::time::Duration::from_millis(20)))
            .ok()
    });
    let mut answer = String::new();
    if let Some(mut stream) = stream {
        let body = "{\"word\": \"hi\"}";
        let _ = write!(
            stream,
            "POST / HTTP/1.1\r\nhost: x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.read_to_string(&mut answer);
    }
    let _ = server.kill();
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(answer.ends_with("\r\n\r\nHI"), "{answer}");
}

#[test]
fn a_program_is_edited_by_its_names() {
    let dir = std::env::temp_dir().join(format!("khipu-edit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let shapes = "struct Point {\n    x: number,\n}\n\nlet scale = 2\n\n// How big it is.\nfn area(w: number) -> number {\n    return w * scale\n}\n\nlet unit = area(1)\n";
    let main = "import shapes from \"shapes.kp\"\nimport { area } from \"lib/more.kp\"\n\nfn read(value) {\n    let area = value.x\n    return area\n}\n\nprint(area(1), shapes.area(2), \"${area(3)}\")\nprint(read(shapes.Point { x: 4 }))\n";
    write("khipu.json", "{}");
    write("shapes.kp", shapes);
    write(
        "lib/more.kp",
        "import { area } from \"../shapes.kp\"\n\nfn twice(w: number) -> number {\n    return area(w) * 2\n}\n",
    );
    write("main.kp", main.replace("shapes.Point", "Point").as_str());
    write(
        "main.kp",
        &read("main.kp").replace(
            "\n\nfn read",
            "\nimport { Point } from \"shapes.kp\"\n\nfn read",
        ),
    );
    let run = || khipu(&["main.kp"], &dir);
    let first = run();
    assert_eq!(first, (0, "2 4 6\n4\n".to_string(), String::new()));

    let before = read("main.kp");
    let (code, out, err) = khipu(&["rename", "--dry-run", "area", "size"], &dir);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("-print(area(1), shapes.area(2), \"${area(3)}\")\n+print(size(1), shapes.size(2), \"${size(3)}\")\n"), "{out}");
    assert!(!out.contains("let area"), "{out}");
    assert_eq!(read("main.kp"), before);

    let (code, out, err) = khipu(&["rename", "--json", "Point.x", "across"], &dir);
    assert_eq!(code, 0, "{err}");
    let lines: Vec<serde_json::Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let files: Vec<_> = lines
        .iter()
        .map(|line| line["file"].as_str().unwrap())
        .collect();
    assert_eq!(files, ["main.kp", "shapes.kp"]);
    assert!(
        lines[1]["diff"]
            .as_str()
            .unwrap()
            .contains("-    x: number,\n+    across: number,\n")
    );
    let warning: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
    assert_eq!(
        (&warning["line"], &warning["kind"]),
        (&6.into(), &"warning".into())
    );
    write(
        "main.kp",
        &read("main.kp").replace("value.x", "value.across"),
    );
    assert_eq!(run(), first);

    let refused = khipu(&["move", "area", "lib/sizes.kp"], &dir);
    assert_eq!(refused.0, 1);
    assert!(
        refused.2.contains("would import each other"),
        "{}",
        refused.2
    );
    assert!(!dir.join("lib/sizes.kp").exists());
    let (code, _, err) = khipu(&["move", "area", "scale", "lib/sizes.kp"], &dir);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        read("lib/sizes.kp"),
        "let scale = 2\n\n// How big it is.\nfn area(w: number) -> number {\n    return w * scale\n}\n"
    );
    assert_eq!(
        read("shapes.kp"),
        "import { area } from \"lib/sizes.kp\"\n\nstruct Point {\n    across: number,\n}\n\nlet unit = area(1)\n"
    );
    assert_eq!(run(), first);

    let (code, _, err) = khipu(&["extract", "main.kp:6-7", "across_of"], &dir);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(read("main.kp").contains("fn read(value) {\n    return across_of(value)\n}\n"));
    assert_eq!(run(), first);

    let taken = khipu(&["rename", "main.kp:read", "print"], &dir);
    assert_eq!(taken.0, 1);
    assert!(taken.2.contains("nothing is changed"), "{}", taken.2);
    assert_eq!(khipu(&["rename", "area"], &dir).0, 2);
    assert_eq!(
        khipu(&["rename", "nothing", "more"], &dir).2,
        "error: no 'nothing' in this project\n"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

struct Client {
    server: std::process::Child,
    replies: std::io::Lines<std::io::BufReader<std::process::ChildStdout>>,
}

impl Client {
    fn new(args: &[&str], dir: &std::path::Path) -> Client {
        use std::io::BufRead;
        let mut server = Command::new(env!("CARGO_BIN_EXE_khipu"))
            .args(args)
            .current_dir(dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let replies = std::io::BufReader::new(server.stdout.take().unwrap()).lines();
        Client { server, replies }
    }

    fn send(&mut self, line: &str) {
        use std::io::Write;
        writeln!(self.server.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    fn next(&mut self) -> serde_json::Value {
        serde_json::from_str(&self.replies.next().unwrap().unwrap()).unwrap()
    }

    fn ask(&mut self, method: &str, params: serde_json::Value) -> serde_json::Value {
        let id = serde_json::json!("one");
        self.send(
            &serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
                .to_string(),
        );
        let reply = self.next();
        assert_eq!((&reply["id"], &reply["jsonrpc"]), (&id, &"2.0".into()));
        reply
    }

    fn call(&mut self, tool: &str, arguments: serde_json::Value) -> (String, bool) {
        let reply = self.ask(
            "tools/call",
            serde_json::json!({ "name": tool, "arguments": arguments }),
        );
        let result = &reply["result"];
        let texts: Vec<&str> = result["content"]
            .as_array()
            .unwrap_or_else(|| panic!("{reply}"))
            .iter()
            .map(|one| one["text"].as_str().unwrap())
            .collect();
        (texts.join("|"), result["isError"].as_bool().unwrap())
    }
}

#[test]
fn the_tools_are_served_to_old_and_new_clients() {
    use serde_json::json;
    let dir = std::env::temp_dir().join(format!("khipu-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    write(
        "main.kp",
        "fn area(w: number) -> number {\n    return w * 2\n}\n\nprint(area(2), Process.args())\n",
    );
    write("wrong.kp", "let a: number = \"x\"\n");
    write("ask.kp", "print(input(\"> \"))\n");
    write("loop.kp", "print(\"on\")\nwhile true {}\n");
    write("in/secret.kp", "print(File.read(\"../wrong.kp\"))\n");
    write("tests.kp", "test \"two\" {\n    assert_eq(1, 2)\n}\n");

    let mut client = Client::new(&["mcp"], &dir);
    let hello = client.ask(
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } }),
    );
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(hello["result"]["serverInfo"]["name"], "khipu");
    client.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    assert_eq!(client.ask("ping", json!({}))["result"], json!({}));
    let listed = client.ask("tools/list", json!({}));
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["check", "test", "run", "api", "rename", "move", "extract"]
    );

    let meta = |version: &str| json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": version, "io.modelcontextprotocol/clientCapabilities": {} } });
    let found = client.ask("server/discover", meta("2026-07-28"));
    assert_eq!(found["result"]["resultType"], "complete");
    assert_eq!(found["result"]["supportedVersions"][0], "2026-07-28");
    let listed = client.ask("tools/list", meta("2026-07-28"));
    assert_eq!(listed["result"]["cacheScope"], "public");
    let old = client.ask("tools/list", meta("1900-01-01"));
    assert_eq!(old["error"]["code"], -32022);
    assert_eq!(old["error"]["data"]["requested"], "1900-01-01");
    assert_eq!(client.ask("no/such", json!({}))["error"]["code"], -32601);
    let unknown = client.ask("tools/call", json!({ "name": "rm" }));
    assert_eq!(unknown["error"]["code"], -32602);
    client.send("{");
    assert_eq!(client.next()["error"]["code"], -32700);

    assert_eq!(
        client.call("check", json!({ "files": ["main.kp"] })),
        ("no errors".to_string(), false)
    );
    let (said, failed) = client.call("check", json!({ "files": ["wrong.kp"] }));
    assert!(said.contains("\"code\":\"K301\"") && !failed, "{said}");
    let (said, failed) = client.call("test", json!({ "files": ["tests.kp"] }));
    assert!(said.contains("\"failed\":1") && !failed, "{said}");
    assert_eq!(
        client.call("run", json!({ "file": "main.kp", "args": ["--json", "b"] })),
        ("4 [\"--json\", \"b\"]\n".to_string(), false)
    );
    assert_eq!(
        client.call("run", json!({ "file": "ask.kp", "input": "hi\n" })),
        ("> hi\n".to_string(), false)
    );
    let (said, failed) = client.call("run", json!({ "file": "loop.kp", "seconds": 1 }));
    assert_eq!(
        (said.as_str(), failed),
        ("on\n|stopped after 1 second", true)
    );
    assert!(
        client
            .call("api", json!({ "name": "File" }))
            .0
            .contains("fn read(")
    );
    let (said, failed) = client.call(
        "rename",
        json!({ "name": "main.kp:area", "to": "size", "dry_run": true }),
    );
    assert!(said.contains("+fn size(w: number)") && !failed, "{said}");
    assert!(
        std::fs::read_to_string(dir.join("main.kp"))
            .unwrap()
            .contains("fn area")
    );
    let (said, failed) = client.call(
        "extract",
        json!({ "file": "main.kp", "first": 2, "last": 2, "name": "twice" }),
    );
    assert!(said.contains("+    return twice(w)") && !failed, "{said}");
    assert!(
        client
            .call("rename", json!({ "name": "nothing", "to": "x" }))
            .1
    );
    for (tool, arguments) in [
        ("check", json!({ "files": [] })),
        ("check", json!({ "files": ["--json"] })),
        ("run", json!({ "file": "main.kp", "secnds": 1 })),
        ("rename", json!({ "name": "area" })),
        ("run", json!({ "file": "main.kp", "folder": "missing" })),
    ] {
        assert!(client.call(tool, arguments.clone()).1, "{arguments}");
    }

    client.send(r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"run","arguments":{"file":"loop.kp"}}}"#);
    client.send(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#);
    assert_eq!(client.ask("ping", json!({}))["result"], json!({}));
    client.send(r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"run","arguments":{"file":"loop.kp"}}}"#);
    drop(client.server.stdin.take());
    assert!(client.replies.next().is_none());
    assert_eq!(client.server.wait().unwrap().code(), Some(0));

    let mut limited = Client::new(&["--allow", "file=in", "mcp"], &dir);
    let (said, _) = limited.call("run", json!({ "file": "secret.kp", "folder": "in" }));
    assert!(said.contains("K804"), "{said}");
    let widened = json!({ "file": "secret.kp", "folder": "in", "allow": ["file=.."] });
    assert!(limited.call("run", widened).1);
    write("in/khipu.json", "{\"main\": \"secret.kp\"}");
    for args in [
        json!([]),
        json!(["--allow", "file=.."]),
        json!(["--record", "tape"]),
    ] {
        let (said, _) = limited.call("run", json!({ "folder": "in", "args": args }));
        assert!(said.contains("K804"), "{said}");
    }
    assert!(!dir.join("in/tape").exists());
    drop(limited.server.stdin.take());
    limited.server.wait().unwrap();

    #[cfg(unix)]
    {
        std::fs::create_dir_all(dir.join("data,env")).unwrap();
        std::os::unix::fs::symlink("data,env", dir.join("link")).unwrap();
        write(
            "home.kp",
            "let home = Process.env(\"HOME\")\nprint(\"reached\")\n",
        );
        let mut linked = Client::new(&["--allow", "file=link", "mcp"], &dir);
        let (said, failed) = linked.call("run", json!({ "file": "home.kp" }));
        assert!(said.contains("a path with a comma") && failed, "{said}");
        drop(linked.server.stdin.take());
        linked.server.wait().unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_measures_what_functions_say_they_cost() {
    let dir = std::env::temp_dir().join(format!("khipu-cli-costs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("costs.kp"),
        "fn total(xs: list<number>) -> number\n    costs len(xs)\n{\n    return xs.sum()\n}\n\nfn place(xs: list<number>) -> number?\n    costs 1\n{\n    return xs.index_of(0)\n}\n\nfn say(n: number)\n    costs 1\n{\n    print(n)\n}\n",
    )
    .unwrap();
    let first = khipu(&["test", "costs.kp"], &dir);
    assert_eq!(
        first,
        (
            1,
            "costs.kp\n  ✓ total: costs len(xs), up to a size of 4096\n  ✗ place: costs 1\n  - say: costs not measured, it uses print\n\n1 passed, 1 failed\n".to_string(),
            "error[K505]: place costs 1, but 8 times len(xs) took 8 times the work, like len(xs)\n --> costs.kp:8\n  |\n8 |     costs 1\n  |     ^^^^^^^\n\n".to_string()
        )
    );
    assert_eq!(khipu(&["test", "costs.kp"], &dir), first);
    let (code, out, err) = khipu(&["test", "--json", "costs.kp"], &dir);
    assert_eq!((code, err.as_str()), (1, ""));
    let lines: Vec<serde_json::Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(
        lines[0],
        serde_json::json!({ "file": "costs.kp", "function": "total", "costs": "len(xs)", "passed": true, "largest": 4096 })
    );
    assert_eq!(lines[1]["error"]["code"], "K505");
    assert_eq!(
        lines[2],
        serde_json::json!({ "file": "costs.kp", "function": "say", "costs": "1", "passed": null, "skipped": "it uses print" })
    );
    assert_eq!(
        khipu(&["costs.kp"], &dir),
        (0, String::new(), String::new())
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
