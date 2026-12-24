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
            "no test has 'nothing' in its name\n".to_string()
        )
    );
    let empty = Folder::new("empty", &[("main.kp", "print(1)\n")]);
    assert_eq!(
        empty.khipu(&["test"]),
        (
            1,
            String::new(),
            "there are no tests here; write one as test \"name\" { ... }\n".to_string()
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
            "test \"for ever\" {\n    while true {\n        File.write(\"alive\", \"${Process.now()}\")\n    }\n}\n",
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
    child.kill().unwrap();
    child.wait().unwrap();
    let stopped = (0..200).any(|_| {
        let before = std::fs::read(&alive).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        !before.is_empty() && std::fs::read(&alive).unwrap() == before
    });
    assert!(stopped, "the tests went on after khipu was gone");
}
