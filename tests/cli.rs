use std::process::Command;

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
        (vec!["test"], "usage: khipu test <file.kp>...\n"),
        (vec!["web"], "usage: khipu web <file.kp> [-o page.html]\n"),
    ] {
        assert_eq!(khipu(&args, &dir), (2, String::new(), usage.to_string()));
    }

    for args in [
        vec!["missing.kp"],
        vec!["fmt", "missing.kp"],
        vec!["test", "missing.kp"],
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
    assert!(
        err.contains("expected ')', got the end of the line"),
        "{err}"
    );

    let (code, _, err) = khipu(&["run"], &dir);
    assert_eq!(code, 1);
    assert!(err.starts_with("error: "), "{err}");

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
            "error: in a spawned task: index 2 is out of range, the length is 2\n --> fault.kp:6\n"
        ),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
