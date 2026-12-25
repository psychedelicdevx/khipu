#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("khipu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir.canonicalize().unwrap())
    }

    fn write(&self, name: &str, contents: impl AsRef<[u8]>) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(program: impl AsRef<Path>, args: &[&str], dir: &Path) -> (i32, String, String) {
    let out = Command::new(program.as_ref())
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

const KHIPU: &str = env!("CARGO_BIN_EXE_khipu");

#[test]
fn a_built_program_runs_without_its_files_and_without_khipu() {
    let here = Folder::new("build");
    here.write(
        "shop/khipu.json",
        r#"{ "name": "shop", "dependencies": { "colors": "path:../colors" }, "files": ["pages", "logo.bin"] }"#,
    );
    here.write(
        "shop/main.kp",
        r#"import { total } from "lib/sums.kp"
import colors from "colors"

let results = channel()

fn work(n: number) {
    import { total } from "lib/sums.kp"
    send(results, total([n, n]))
}

spawn(work, 4)
print(colors.red("total"), total([1, 2]), receive(results))
print(Process.args())
print(File.read("pages/home.html"), File.read_bytes("./logo.bin").len(), File.list("pages"))
print(File.exists("pages"), File.exists("pages/home.html"), File.exists("pages/no.html"))
if Process.args().contains("write") {
    File.write("logo.bin", "x")
}
"#,
    );
    here.write(
        "shop/lib/sums.kp",
        "if Process.args().contains(\"fail\") {\n    let none_of_them: list<number> = []\n    print(none_of_them[0])\n}\n\nfn total(items: list<number>) -> number {\n    let sum = 0\n    for item in items {\n        sum = sum + item\n    }\n    return sum\n}\n",
    );
    here.write("shop/pages/home.html", "<p>é</p>");
    here.write("shop/pages/parts/foot.html", "");
    here.write("shop/logo.bin", [0, 255, 7]);
    here.write(
        "colors/main.kp",
        "fn red(text: string) -> string {\n    return \"<${text}>\"\n}\n",
    );
    let shop = here.0.join("shop");
    assert_eq!(run(KHIPU, &["install"], &shop).0, 0);
    let (code, out, err) = run(KHIPU, &["build"], &shop);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        out.starts_with("wrote shop, ") && out.ends_with(" MB\n"),
        "{out}"
    );

    let away = Folder::new("built");
    std::fs::rename(shop.join("shop"), away.0.join("app")).unwrap();
    for folder in ["shop", "colors"] {
        std::fs::remove_dir_all(here.0.join(folder)).unwrap();
    }
    let app = away.0.join("app");
    let shown = |args: &str| {
        format!("<total> 3 8\n{args}\n<p>é</p> 3 [\"home.html\", \"parts\"]\ntrue true false\n")
    };
    assert_eq!(run(&app, &[], &away.0), (0, shown("[]"), String::new()));
    let args = ["--help", "--json", "test", "x.kp"];
    let said = shown(r#"["--help", "--json", "test", "x.kp"]"#);
    assert_eq!(run(&app, &args, &away.0), (0, said, String::new()));

    let (code, _, err) = run(&app, &["fail"], &away.0);
    assert_eq!(code, 1);
    assert!(err.contains(" --> shop/lib/sums.kp:3"), "{err}");
    assert!(err.contains("print(none_of_them[0])"), "{err}");
    let (code, _, err) = run(&app, &["write"], &away.0);
    assert_eq!(code, 1);
    assert!(
        err.contains("cannot write logo.bin: it is inside the program and cannot change"),
        "{err}"
    );

    if cfg!(target_os = "macos") {
        let (code, _, err) = run("codesign", &["--verify", "--strict", "app"], &away.0);
        assert_eq!(code, 0, "{err}");
    }
    let base = app.to_str().unwrap();
    here.write("one.kp", "print(1)\n");
    let (code, _, err) = run(KHIPU, &["build", "one.kp", "--target", base], &here.0);
    assert_eq!(code, 1);
    assert_eq!(
        err,
        format!("error: cannot build with {base}: it carries a program already\n")
    );
}

#[test]
fn a_program_with_a_mistake_is_not_built() {
    let here = Folder::new("unbuilt");
    here.write("lib.kp", "let x: number = \"one\"\n");
    here.write("main.kp", "import lib from \"lib.kp\"\nprint(lib.x)\n");
    here.write("lost.kp", "import lib from \"gone.kp\"\n");
    here.write("fine.kp", "print(1)\n");
    let fails = |args: &[&str]| {
        let (code, out, err) = run(KHIPU, args, &here.0);
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}: {err}");
        err
    };
    let said = fails(&["build", "main.kp"]);
    assert!(
        said.contains("lib.kp:1") && !said.contains("main.kp"),
        "{said}"
    );
    assert!(fails(&["build", "lost.kp"]).contains("gone.kp"));
    assert!(fails(&["build", "none.kp"]).starts_with("could not read none.kp: "));
    assert_eq!(
        fails(&["build", "fine.kp", "-o", "fine.kp"]),
        "error: fine.kp is a file of the program; choose another name with -o\n"
    );
    assert_eq!(
        fails(&["build", "fine.kp", "--target", "lib.kp"]),
        "error: cannot build with lib.kp: it is not a khipu that can carry a program\n"
    );
    for (files, message) in [
        (r#""a""#, "files in khipu.json should be a list of paths"),
        (
            r#"["../x"]"#,
            "khipu.json names ../x in files, which leads outside the project",
        ),
        (
            r#"["a"]"#,
            "khipu.json names a in files: No such file or directory (os error 2)",
        ),
    ] {
        here.write("p/x", "");
        here.write("x", "");
        here.write("p/main.kp", "print(1)\n");
        here.write("p/khipu.json", format!("{{ \"files\": {files} }}"));
        assert_eq!(
            fails(&["build", "p/main.kp"]),
            format!("error: {message}\n")
        );
    }
    let mut left: Vec<_> = std::fs::read_dir(&here.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["fine.kp", "lib.kp", "lost.kp", "main.kp", "p", "x"]);
}

#[test]
fn a_project_cannot_choose_a_place_outside_the_folder_it_is_built_in() {
    let here = Folder::new("named");
    here.write("p/main.kp", "print(1)\n");
    let absolute = here.0.join("absolute").display().to_string();
    for name in ["../x", "/tmp/x", &absolute, "", ".", "..", "a/b", ".zshrc"] {
        here.write("p/khipu.json", format!("{{ \"name\": {name:?} }}"));
        assert_eq!(
            run(KHIPU, &["build"], &here.0.join("p")),
            (
                1,
                String::new(),
                format!(
                    "error: the name in khipu.json is {name:?}, which cannot name the file (use lowercase letters, digits, - and _); choose one with -o\n"
                )
            )
        );
    }
    let mut left: Vec<_> = std::fs::read_dir(here.0.join("p"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["khipu.json", "main.kp"]);
    assert_eq!(std::fs::read_dir(&here.0).unwrap().count(), 1);
    let (code, _, err) = run(KHIPU, &["build", "-o", "../chosen"], &here.0.join("p"));
    assert_eq!(code, 0, "{err}");
    assert_eq!(run(here.0.join("chosen"), &[], &here.0).1, "1\n");
}

#[test]
fn a_watched_program_runs_again_and_a_mistake_keeps_the_old_server() {
    use std::io::{BufRead, BufReader};
    let here = Folder::new("watch");
    here.write("lib.kp", "let word = \"one\"\n");
    here.write(
        "main.kp",
        "import lib from \"lib.kp\"\nprint(lib.word, Process.args())\n",
    );
    let start = |args: &[&str]| {
        let mut child = Command::new(KHIPU)
            .args(args)
            .current_dir(&here.0)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        for stream in [
            Box::new(out) as Box<dyn std::io::Read + Send>,
            Box::new(err),
        ] {
            let tell = tell.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    let _ = tell.send(line);
                }
            });
        }
        (child, told)
    };
    let until = |told: &std::sync::mpsc::Receiver<String>, wanted: &str| loop {
        let line = told.recv_timeout(std::time::Duration::from_secs(30));
        if line
            .unwrap_or_else(|_| panic!("no line with {wanted}"))
            .contains(wanted)
        {
            break;
        }
    };
    let end = |mut child: std::process::Child| {
        let pid = child.id().to_string();
        assert!(Command::new("kill").arg(pid).status().unwrap().success());
        assert_eq!(child.wait().unwrap().code(), Some(0));
    };

    let (child, told) = start(&["watch", "--allow", "none", "main.kp", "a"]);
    until(&told, "one [\"a\"]");
    until(&told, "khipu watch: ended after ");
    here.write("lib.kp", "let word = \"second\"\n");
    until(&told, "second [\"a\"]");
    here.write("lib.kp", "let word = \n");
    until(&told, "lib.kp:1");
    until(&told, "khipu watch: ended with status 1 after ");
    end(child);

    let port = std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let serve = |answer: &str| {
        let text = format!(
            "fn handle(request: Request) -> Response {{\n    return Response.text({answer})\n}}\nprint(\"ready\", {answer})\nHttp.serve({port}, handle)\n"
        );
        here.write("server.kp", text);
    };
    let ask = || {
        use std::io::{Read, Write};
        let mut answer = String::new();
        for _ in 0..200 {
            if let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", port)) {
                let head = "GET / HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n";
                stream.write_all(head.as_bytes()).unwrap();
                let _ = stream.read_to_string(&mut answer);
                if answer.starts_with("HTTP/1.1 ") {
                    break;
                }
                answer.clear();
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        answer
    };
    serve("\"first\"");
    let (child, told) = start(&["watch", "server.kp"]);
    until(&told, "ready first");
    assert!(ask().ends_with("first"));
    serve("missing");
    until(&told, "server.kp changed and has a mistake");
    assert!(ask().ends_with("first"));
    serve("\"third\"");
    until(&told, "ready third");
    assert!(ask().ends_with("third"));
    end(child);
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    let (code, _, err) = run(KHIPU, &["watch", "fmt"], &here.0);
    assert_eq!(code, 1);
    assert_eq!(
        err,
        "error: khipu watch takes a file, run, test or check, got 'fmt'\n"
    );
}

#[test]
fn the_install_script_puts_a_checked_download_in_place() {
    let here = Folder::new("install");
    here.write("khipu", "#!/bin/sh\necho khipu 9.9.9\n");
    let sh = |script: &str| {
        let out = Command::new("sh")
            .args(["-c", script])
            .current_dir(&here.0)
            .env("KHIPU_INSTALL", here.0.join("bin"))
            .env("KHIPU_FROM", format!("file://{}", here.0.display()))
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (out.status.success(), text(&out.stdout) + &text(&out.stderr))
    };
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/install.sh");
    let (packed, said) = sh("chmod +x khipu
        for system in apple-darwin unknown-linux-gnu; do
            for processor in aarch64 x86_64; do
                tar -czf khipu-$processor-$system.tar.gz khipu
            done
        done
        for file in *.tar.gz; do
            if command -v sha256sum >/dev/null; then sha256sum $file; else shasum -a 256 $file; fi > $file.sha256
        done");
    assert!(packed, "{said}");
    let (installed, said) = sh(script);
    assert!(installed, "{said}");
    assert!(said.contains("installed khipu 9.9.9 as "), "{said}");
    assert!(said.contains("add it to your PATH with: "), "{said}");
    assert_eq!(
        run(here.0.join("bin/khipu"), &[], &here.0).1,
        "khipu 9.9.9\n"
    );

    assert!(sh("rm bin/khipu; for file in *.tar.gz; do echo more >> $file; done").0);
    let (installed, said) = sh(script);
    assert!(!installed && said.contains(" is damaged: "), "{said}");
    assert!(!here.0.join("bin/khipu").exists());
}
