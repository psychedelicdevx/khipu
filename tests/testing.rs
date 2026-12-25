use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value as Json, json};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Folder {
        let dir = std::env::temp_dir().join(format!("khipu-testing-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = Folder(dir);
        for (file, source) in files {
            folder.write(file, source);
        }
        folder
    }

    fn write(&self, file: &str, source: &str) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }

    fn khipu(&self, words: &[&str]) -> (i32, String, String) {
        khipu_in(&self.0, words)
    }

    fn lines(&self, words: &[&str]) -> Vec<Json> {
        let (_, out, _) = self.khipu(words);
        out.lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn khipu_in(dir: &Path, words: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(words)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

const SLOW: &str = "test \"slow sum\" {\n    let n = 0\n    while n < 3000000 {\n        n = n + [1][0]\n    }\n    print(\"from a\")\n    assert_eq(n, 3000000)\n}\n";

#[test]
fn a_whole_project_is_tested_in_the_order_of_its_files() {
    let folder = Folder::new(
        "project",
        &[
            ("khipu.json", "{\"name\": \"shop\", \"main\": \"main.kp\"}"),
            ("a.kp", SLOW),
            ("b/c.kp", "test \"quick\" {\n    assert(1 < 2)\n}\n"),
            ("main.kp", "print(\"never runs\")\n"),
            ("target/x.kp", "test \"not ours\" {\n}\n"),
        ],
    );
    let wanted = "a.kp\nfrom a\n  ✓ slow sum\nb/c.kp\n  ✓ quick\n\n2 passed, 0 failed\n";
    let passed = (0, wanted.to_string(), String::new());
    assert_eq!(folder.khipu(&["test"]), passed);
    assert_eq!(folder.khipu(&["test", "--jobs", "1"]), passed);
    assert_eq!(folder.khipu(&["test", "."]), passed);
    let (code, out, _) = khipu_in(&folder.0.join("b"), &["test"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("✓ slow sum") && out.contains("✓ quick"),
        "{out}"
    );
    assert_eq!(
        folder.khipu(&["test", "b"]),
        (
            0,
            "b/c.kp\n  ✓ quick\n\n1 passed, 0 failed\n".to_string(),
            String::new()
        )
    );
}

#[test]
fn only_the_tests_with_a_text_in_their_name_run() {
    let folder = Folder::new(
        "only",
        &[
            (
                "a.kp",
                "fn half(n: number) -> number\n    example half(4) == 2\n    ensures result * 2 == n\n{\n    return n / 2\n}\nfn other(n: number) -> number\n    ensures result == n\n{\n    return n\n}\ntest \"halves\" {\n    assert_eq(half(8), 4)\n}\ntest \"breaks\" {\n    assert(false)\n}\n",
            ),
            (
                "b.kp",
                "print(\"loaded\")\ntest \"breaks too\" {\n    assert(false)\n}\n",
            ),
        ],
    );
    assert_eq!(
        folder.khipu(&["test", "--only", "hal", "a.kp", "b.kp"]),
        (
            0,
            "a.kp\n  ✓ half: half(4) == 2\n  ✓ halves\n  ✓ half: 1000 random calls\n\n3 passed, 0 failed\n".to_string(),
            String::new()
        )
    );
    assert_eq!(
        folder.khipu(&["test", "--only", "nothing"]),
        (
            1,
            String::new(),
            "error: no test has 'nothing' in its name\n".to_string()
        )
    );
    let empty = Folder::new("empty", &[("main.kp", "print(1)\n")]);
    assert_eq!(
        empty.khipu(&["test"]),
        (
            1,
            String::new(),
            "error: there are no tests here; write one as test \"name\" { ... }\n".to_string()
        )
    );
}

#[test]
fn the_slowest_tests_are_shown_when_asked() {
    let folder = Folder::new(
        "slowest",
        &[("a.kp", SLOW), ("b.kp", "test \"quick\" {\n}\n")],
    );
    let (code, out, _) = folder.khipu(&["test", "--slowest"]);
    assert_eq!(code, 0);
    let tail: Vec<&str> = out.lines().skip_while(|line| *line != "slowest:").collect();
    assert!(tail[1].ends_with(" ms  a.kp: slow sum"), "{out}");
    assert!(tail[2].ends_with(" ms  b.kp: quick"), "{out}");
    let lines = folder.lines(&["test", "--json", "--slowest"]);
    let slowest = &lines.last().unwrap()["slowest"];
    assert_eq!(slowest[0]["test"], "a.kp: slow sum");
    assert!(slowest[0]["ms"].as_f64().unwrap() > slowest[1]["ms"].as_f64().unwrap());
}

#[test]
fn a_program_that_exits_in_a_test_does_not_pass() {
    let folder = Folder::new(
        "exits",
        &[
            (
                "a.kp",
                "test \"leaves\" {\n    Process.exit(0)\n}\ntest \"after\" {\n}\n",
            ),
            ("b.kp", "test \"quick\" {\n}\n"),
        ],
    );
    assert_eq!(
        folder.khipu(&["test"]),
        (
            1,
            "a.kp\nb.kp\n  ✓ quick\n\n1 passed, 1 failed\n".to_string(),
            "error: a.kp: the tests ended early, with status 0\n".to_string()
        )
    );
    let lines = folder.lines(&["test", "--json"]);
    assert_eq!(lines[0]["passed"], false);
    assert_eq!(
        lines[0]["error"]["message"],
        "a.kp: the tests ended early, with status 0"
    );
    assert_eq!(
        *lines.last().unwrap(),
        json!({ "passed": 1, "failed": 1, "unimplemented": 0 })
    );
}

#[cfg(unix)]
#[test]
fn the_tests_end_when_khipu_is_stopped() {
    let folder = Folder::new(
        "stopped",
        &[(
            "a.kp",
            "test \"for ever\" {\n    while true {\n        File.append(\"alive\", \"on \")\n    }\n}\n",
        )],
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(["test", "a.kp"])
        .current_dir(&folder.0)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let alive = folder.0.join("alive");
    while !alive.exists() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let part = format!("--part {} ", child.id());
    let running = || {
        let listed = Command::new("ps").args(["-Awwo", "command"]).output();
        String::from_utf8_lossy(&listed.unwrap().stdout).contains(&part)
    };
    assert!(running(), "the tests should run in a process of their own");
    child.kill().unwrap();
    child.wait().unwrap();
    let ended = (0..200).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        !running()
    });
    assert!(ended, "the tests went on after khipu was gone");
}

#[test]
fn before_and_after_run_around_every_test() {
    let folder = Folder::new(
        "around",
        &[(
            "a.kp",
            "let seen: list<string> = []\nfn twice(n: number) -> number\n    example twice(2) == 4\n{\n    return n * 2\n}\nbefore {\n    seen = [\"fresh\"]\n}\nafter {\n    print(seen.join(\" \"))\n}\ntest \"one\" {\n    push(seen, \"one\")\n    assert_eq(seen.len(), 2)\n}\ntest \"two\" {\n    push(seen, \"two\")\n    assert_eq(seen.len(), 3)\n}\ntest \"three\" fails \"out of range\" {\n    print(seen[1])\n}\n",
        )],
    );
    let (code, out, err) = folder.khipu(&["test"]);
    assert_eq!(code, 1);
    assert_eq!(
        out,
        "a.kp\n  ✓ twice: twice(2) == 4\nfresh one\n  ✓ one\nfresh two\n  ✗ two\nfresh\n  ✓ three\n\n3 passed, 1 failed\n"
    );
    assert!(err.starts_with("error[K503]: expected 3, got 2\n"), "{err}");

    folder.write(
        "a.kp",
        "let ready = false\nbefore {\n    assert(ready, \"not ready\")\n}\ntest \"one\" fails \"not ready\" {\n}\n",
    );
    let (code, _, err) = folder.khipu(&["test"]);
    assert_eq!(code, 1);
    assert!(
        err.starts_with("error[K503]: assertion failed: not ready\n --> a.kp:3\n"),
        "{err}"
    );

    folder.write(
        "a.kp",
        "after {\n    assert(false, \"left open\")\n}\ntest \"one\" {\n}\n",
    );
    let (code, _, err) = folder.khipu(&["test"]);
    assert_eq!(code, 1);
    assert!(err.contains("assertion failed: left open"), "{err}");

    folder.write("a.kp", "fn f() {\n    before {\n    }\n}\n");
    let (_, _, err) = folder.khipu(&["check", "a.kp"]);
    assert!(
        err.starts_with(
            "error[K105]: 'before' can only be written at the top level\n --> a.kp:2\n"
        ),
        "{err}"
    );
    folder.write(
        "a.kp",
        "let before = [1]\nlet after = 2\npush(before, after)\nafter = before.len()\nprint(before, after)\n",
    );
    assert_eq!(
        folder.khipu(&["a.kp"]),
        (0, "[1, 2] 2\n".to_string(), String::new())
    );
    folder.write(
        "a.kp",
        "struct Span {\n    before: number\n    after: number\n}\nfn after(before: number) -> number {\n    return before + 1\n}\nfn wait() {\n    let after = Time.after(0.01)\n    select {\n        receive(after) => print(\"over\")\n    }\n}\nlet before = true\nif before {\n    print(after(1))\n}\nlet span = Span { before: 1, after: 2 }\nspan.after = 3\nprint(span.before, span.after, { before: before, after: 4 }.after)\nwait()\nbefore = false\nbefore {\n    before = true\n}\ntest \"one\" {\n    assert(before)\n    let after = [1]\n    assert_eq(after[0], 1)\n}\n",
    );
    assert_eq!(
        folder.khipu(&["a.kp"]),
        (0, "2\n1 3 4\nover\n".to_string(), String::new())
    );
    assert_eq!(folder.khipu(&["test", "a.kp"]).0, 0);
}

#[test]
fn a_snapshot_is_written_when_asked_and_held_to_after() {
    let page = "struct Card {\n    title: string\n    tags: list<string>\n}\nlet card = Card { title: \"one\", tags: [\"a\", \"b\"] }\ntest \"page\" {\n    assert_snapshot(\"page\", \"<h1>one</h1>\\n<p>two</p>\")\n    assert_snapshot(\"card\", card)\n    assert_snapshot(\"many\", { zoo: range(40), about: { b: 1, a: \"x\" } })\n}\n";
    let folder = Folder::new("snapshots", &[("pages/a.kp", page)]);
    let (code, _, err) = folder.khipu(&["test"]);
    assert_eq!(code, 1);
    assert!(
        err.starts_with("error[K508]: there is no snapshot 'page' yet; khipu test --update writes pages/snapshots/a/page.txt\n --> pages/a.kp:7\n"),
        "{err}"
    );
    let written = "pages/a.kp\n  ✓ page\n  wrote pages/snapshots/a/page.txt\n  wrote pages/snapshots/a/card.txt\n  wrote pages/snapshots/a/many.txt\n\n1 passed, 0 failed\n";
    assert_eq!(
        folder.khipu(&["test", "--update"]),
        (0, written.to_string(), String::new())
    );
    let passed = "pages/a.kp\n  ✓ page\n\n1 passed, 0 failed\n";
    for words in [vec!["test"], vec!["test", "--update"]] {
        assert_eq!(folder.khipu(&words), (0, passed.to_string(), String::new()));
    }
    let read = |name: &str| {
        std::fs::read_to_string(folder.0.join("pages/snapshots/a").join(name)).unwrap()
    };
    assert_eq!(read("page.txt"), "<h1>one</h1>\n<p>two</p>\n");
    assert_eq!(
        read("card.txt"),
        "Card {title: \"one\", tags: [\"a\", \"b\"]}\n"
    );
    let many = read("many.txt");
    assert!(
        many.starts_with("{\n    about: {a: \"x\", b: 1},\n    zoo: [\n        0,\n        1,\n"),
        "{many}"
    );

    folder.write("pages/a.kp", &page.replace("two", "three"));
    let (code, _, err) = folder.khipu(&["test"]);
    assert_eq!(code, 1);
    assert!(
        err.starts_with("error[K508]: snapshot 'page' differs: expected \"<p>two</p>\", got \"<p>three</p>\" on line 2 of the text\n    <h1>one</h1>\n  - <p>two</p>\n  + <p>three</p>\n"),
        "{err}"
    );
    let (code, _, err) = folder.khipu(&["test", "--allow", "none"]);
    assert_eq!(code, 1);
    assert!(err.starts_with("error[K804]: "), "{err}");

    for (call, message) in [
        (
            "assert_snapshot(\"../x\", 1)",
            "error[K402]: 'name' should be up to 100 letters, digits, spaces, '-', '_' and '.', got \"../x\"\n",
        ),
        (
            "assert_snapshot(\"x\", 1)\n    assert_snapshot(\"X\", 2)",
            "error[K508]: snapshot 'X' is taken twice with different values\n",
        ),
    ] {
        folder.write("pages/a.kp", &format!("test \"t\" {{\n    {call}\n}}\n"));
        let (_, _, err) = folder.khipu(&["test", "--update"]);
        assert!(err.starts_with(message), "{err}");
    }
    let outside = folder.0.join("outside");
    for name in [
        "../../../outside",
        "..",
        ".",
        "",
        "a/b",
        "a\\b",
        "C:x",
        " x",
        outside.to_str().unwrap(),
    ] {
        folder.write(
            "pages/a.kp",
            &format!("test \"t\" {{\n    assert_snapshot({name:?}, 1)\n}}\n"),
        );
        let (code, _, err) = folder.khipu(&["test", "--update"]);
        assert_eq!(code, 1, "{name}");
        assert!(
            err.starts_with("error[K402]: 'name' should be up to 100 letters"),
            "{name}: {err}"
        );
    }
    assert!(!folder.0.join("outside.txt").exists());
    assert_eq!(
        std::fs::read_dir(folder.0.join("pages/snapshots/a"))
            .unwrap()
            .count(),
        4
    );
    folder.write("pages/a.kp", "assert_snapshot(\"x\", 1)\n");
    let (_, _, err) = folder.khipu(&["pages/a.kp"]);
    assert!(
        err.starts_with("error[K508]: assert_snapshot needs khipu test, which knows where snapshots are\n --> pages/a.kp:1\n"),
        "{err}"
    );
}

#[test]
fn a_test_that_fails_is_recorded_and_can_be_replayed() {
    let folder = Folder::new(
        "recorded",
        &[(
            "a.kp",
            "let start = Process.now()\nfn shout(out: channel, n: number) {\n    if n == 3 {\n        assert(false, \"n is ${n}\")\n    }\n    send(out, n)\n}\nbefore {\n    print(\"before\")\n}\ntest \"fine\" {\n}\ntest \"picks one\" {\n    let picked = Math.random_int(1, 1000000)\n    print(\"picked\", picked)\n    assert_eq(picked, 0)\n}\ntest \"in a task\" {\n    let out = channel()\n    for n in range(5) {\n        spawn(shout, out, n)\n    }\n    for _ in range(4) {\n        print(receive(out))\n    }\n    receive(out)\n}\n",
        )],
    );
    let (code, out, _) = folder.khipu(&["test", "--record", "tapes"]);
    assert_eq!(code, 1);
    assert!(
        out.contains(
            "  recorded: khipu replay tapes/a-picks-one.tape\n  recorded: khipu replay tapes/a-in-a-task.tape\n\n1 passed, 2 failed\n"
        ),
        "{out}"
    );
    folder.write("a.kp", "print(\"changed\")\n");
    let first = folder.khipu(&["replay", "tapes/a-picks-one.tape"]);
    assert_eq!(first.0, 1);
    assert!(
        first.1.starts_with("a.kp\nbefore\npicked ")
            && first.1.ends_with("\n  ✗ picks one\n\n0 passed, 1 failed\n"),
        "{}",
        first.1
    );
    let picked = first.1.split("picked ").nth(1).unwrap();
    let picked = picked.lines().next().unwrap();
    assert!(
        first.2.starts_with(&format!(
            "error[K503]: expected 0, got {picked}\n  --> a.kp:16\n"
        )),
        "{}",
        first.2
    );
    assert_eq!(folder.khipu(&["replay", "tapes/a-picks-one.tape"]), first);
    let second = folder.khipu(&["replay", "tapes/a-in-a-task.tape"]);
    assert_eq!(second.0, 1);
    assert!(
        second.2.contains("assertion failed: n is 3"),
        "{}",
        second.2
    );
    for _ in 0..5 {
        assert_eq!(folder.khipu(&["replay", "tapes/a-in-a-task.tape"]), second);
    }

    folder.write(
        "a.kp",
        "test \"once\" {\n    assert(File.exists(\"seen\"), \"first time\")\n}\nafter {\n    File.write(\"seen\", \"\")\n}\n",
    );
    let lines = folder.lines(&["test", "--json", "--record", "tapes"]);
    assert_eq!(
        lines[1],
        json!({ "file": "a.kp", "test": "once", "recording": null, "runs": 20 })
    );
    assert!(!folder.0.join("tapes/a-once.tape").exists());
}
