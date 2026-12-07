use std::process::Command;

use serde_json::Value as Json;

fn program(name: &str, source: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("khipu-log-{name}-{}.kp", std::process::id()));
    std::fs::write(&path, source).unwrap();
    path
}

fn parsed(stderr: &str) -> Vec<Json> {
    stderr
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("not JSON: {line}")))
        .collect()
}

#[test]
fn two_threads_writing_at_once_never_split_a_line() {
    let path = program(
        "threads",
        "let padding = \"x\".repeat(4000)\nlet done = channel()\nfor writer in range(2) {\n    spawn(fn() {\n        for i in range(1000) {\n            Log.info(\"line\", { writer: writer, i: i, padding: padding })\n        }\n        send(done, writer)\n    })\n}\nreceive(done)\nreceive(done)\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(&path)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&path);
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines = parsed(&stderr);
    assert_eq!(lines.len(), 2000);
    for writer in 0..2 {
        let seen: Vec<f64> = lines
            .iter()
            .filter(|line| line["writer"] == writer)
            .map(|line| line["i"].as_f64().unwrap())
            .collect();
        assert_eq!(seen, (0..1000).map(f64::from).collect::<Vec<_>>());
    }
    assert!(
        lines
            .iter()
            .all(|line| line["padding"].as_str().unwrap().len() == 4000)
    );
}
