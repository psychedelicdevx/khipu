use std::io::Read;
use std::path::PathBuf;
use std::rc::Rc;

use super::{accepts, files, part_of};
use crate::value::Value;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folder(name: &str) -> Folder {
    let dir = std::env::temp_dir().join(format!("khipu-files-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("public/sub")).unwrap();
    std::fs::create_dir_all(dir.join("public/empty")).unwrap();
    for (file, text) in [
        ("secret.txt", "secret"),
        ("public/index.html", "<h1>home</h1>"),
        ("public/a b+c.txt", "0123456789"),
        ("public/.env", "secret"),
        ("public/sub/index.html", "sub"),
        ("public/style.css", &"body { margin: 0 }\n".repeat(100)),
    ] {
        std::fs::write(dir.join(file), text).unwrap();
    }
    Folder(dir)
}

struct Answer {
    status: f64,
    body: Value,
    headers: Value,
}

impl Answer {
    fn header(&self, name: &str) -> String {
        super::header(&self.headers, name).unwrap_or_default()
    }

    fn text(&self) -> String {
        match &self.body {
            Value::Bytes(bytes) => String::from_utf8_lossy(bytes).into_owned(),
            body => body.to_string(),
        }
    }
}

fn ask_as(method: &str, folder: &Folder, path: &str, headers: &[(&str, &str)]) -> Answer {
    let public = folder.0.join("public");
    let headers = headers
        .iter()
        .map(|(name, value)| (Rc::from(*name), Value::str(value)))
        .collect();
    let answer = files(&[
        Value::str(public.to_str().unwrap()),
        Value::str(method),
        Value::str(path),
        Value::record(headers),
    ]);
    let Value::List(parts) = answer.unwrap() else {
        panic!("not a list");
    };
    let mut parts = parts.borrow().to_vec();
    let (headers, body) = (parts.pop().unwrap(), parts.pop().unwrap());
    let Some(Value::Number(status)) = parts.pop() else {
        panic!("no status");
    };
    Answer {
        status,
        body,
        headers,
    }
}

fn ask(folder: &Folder, path: &str, headers: &[(&str, &str)]) -> Answer {
    ask_as("GET", folder, path, headers)
}

#[test]
fn a_folder_is_served_with_types_and_index_pages() {
    let folder = folder("pages");
    for (path, status, body, kind) in [
        ("/", 200.0, "<h1>home</h1>", "text/html; charset=utf-8"),
        (
            "/index.html",
            200.0,
            "<h1>home</h1>",
            "text/html; charset=utf-8",
        ),
        ("/sub/", 200.0, "sub", "text/html; charset=utf-8"),
        (
            "/a%20b+c.txt",
            200.0,
            "0123456789",
            "text/plain; charset=utf-8",
        ),
        (
            "/sub",
            301.0,
            "moved permanently",
            "text/plain; charset=utf-8",
        ),
        ("/empty", 404.0, "not found", "text/plain; charset=utf-8"),
        ("/empty/", 404.0, "not found", "text/plain; charset=utf-8"),
        (
            "/index.html/",
            404.0,
            "not found",
            "text/plain; charset=utf-8",
        ),
        ("/none", 404.0, "not found", "text/plain; charset=utf-8"),
    ] {
        let answer = ask(&folder, path, &[]);
        assert_eq!(
            (answer.status, answer.text().as_str()),
            (status, body),
            "{path}"
        );
        assert_eq!(answer.header("content-type"), kind, "{path}");
    }
    assert_eq!(ask(&folder, "/sub", &[]).header("location"), "/sub/");
    let refused = ask_as("POST", &folder, "/", &[]);
    assert_eq!(
        (refused.status, refused.header("allow").as_str()),
        (405.0, "GET, HEAD")
    );
}

#[test]
fn no_path_leads_out_of_the_folder_or_to_a_hidden_file() {
    let folder = folder("out");
    std::os::unix::fs::symlink(
        folder.0.join("secret.txt"),
        folder.0.join("public/link.txt"),
    )
    .unwrap();
    std::os::unix::fs::symlink("index.html", folder.0.join("public/own.html")).unwrap();
    for path in [
        "/../secret.txt",
        "/%2e%2e/secret.txt",
        "/sub/../../secret.txt",
        "/..%2fsecret.txt",
        "/%2e%2e%2fsecret.txt",
        "/..\\secret.txt",
        "/sub/..",
        "//secret.txt",
        "//evil.example/sub",
        "/.env",
        "/%2eenv",
        "/link.txt",
        "/index.html%00.txt",
        "secret.txt",
        "",
        "*",
    ] {
        assert_eq!(ask(&folder, path, &[]).status, 404.0, "{path}");
    }
    assert_eq!(ask(&folder, "/own.html", &[]).status, 200.0);
}

#[test]
fn a_file_the_client_has_already_is_not_sent_again() {
    let folder = folder("known");
    let first = ask(&folder, "/", &[]);
    let (tag, modified) = (first.header("etag"), first.header("last-modified"));
    assert!(tag.starts_with("\"d-"), "{tag}");
    assert!(modified.ends_with(" GMT"), "{modified}");
    for (name, value, status) in [
        ("if-none-match", tag.as_str(), 304.0),
        ("if-none-match", &format!("\"x\", W/{tag}"), 304.0),
        ("if-none-match", "*", 304.0),
        ("if-none-match", "\"x\"", 200.0),
        ("if-modified-since", &modified, 304.0),
        ("if-modified-since", "Thu, 01 Jan 1970 00:00:00 GMT", 200.0),
    ] {
        let answer = ask(&folder, "/", &[(name, value)]);
        assert_eq!(answer.status, status, "{name}: {value}");
        assert_eq!(answer.header("etag"), tag);
        assert_eq!(answer.text().is_empty(), status == 304.0);
    }
    let both = [
        ("if-none-match", "\"x\""),
        ("if-modified-since", modified.as_str()),
    ];
    assert_eq!(ask(&folder, "/", &both).status, 200.0);
}

#[test]
fn a_part_of_a_file_can_be_asked_for() {
    let folder = folder("parts");
    let path = "/a%20b+c.txt";
    for (range, status, body, place) in [
        ("bytes=0-3", 206.0, "0123", "bytes 0-3/10"),
        ("bytes=7-", 206.0, "789", "bytes 7-9/10"),
        ("bytes=-2", 206.0, "89", "bytes 8-9/10"),
        ("bytes=-20", 206.0, "0123456789", "bytes 0-9/10"),
        (
            "bytes=5-99999999999999999999",
            206.0,
            "56789",
            "bytes 5-9/10",
        ),
        ("bytes=10-", 416.0, "", "bytes */10"),
        ("bytes=-0", 416.0, "", "bytes */10"),
        ("bytes=3-1", 200.0, "0123456789", ""),
        ("bytes=0-1,3-4", 200.0, "0123456789", ""),
        ("lines=0-1", 200.0, "0123456789", ""),
    ] {
        let answer = ask(&folder, path, &[("range", range)]);
        assert_eq!(
            (answer.status, answer.text().as_str()),
            (status, body),
            "{range}"
        );
        assert_eq!(answer.header("content-range"), place, "{range}");
    }
    let tag = ask(&folder, path, &[]).header("etag");
    let part = |known: &str| {
        ask(
            &folder,
            path,
            &[("range", "bytes=0-0"), ("if-range", known)],
        )
    };
    assert_eq!(part(&tag).status, 206.0);
    assert_eq!(part("\"old\"").status, 200.0);
    assert_eq!(part_of("bytes=0-0", 0), Some(None));
}

#[test]
fn text_is_compressed_and_a_file_compressed_before_is_preferred() {
    let folder = folder("small");
    let plain = ask(&folder, "/style.css", &[]);
    assert_eq!(plain.header("content-encoding"), "");
    assert_eq!(plain.header("vary"), "accept-encoding");
    let gzip = [("accept-encoding", "gzip, br;q=0")];
    for _ in 0..2 {
        let small = ask(&folder, "/style.css", &gzip);
        assert_eq!(small.header("content-encoding"), "gzip");
        assert_ne!(small.header("etag"), plain.header("etag"));
        let Value::Bytes(bytes) = &small.body else {
            panic!("no bytes");
        };
        let mut text = String::new();
        flate2::read::GzDecoder::new(bytes.as_slice())
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, plain.text());
        let known = small.header("etag");
        let again = [gzip[0], ("if-none-match", known.as_str())];
        assert_eq!(ask(&folder, "/style.css", &again).status, 304.0);
    }
    assert_eq!(ask(&folder, "/", &gzip).header("content-encoding"), "");
    let part = [gzip[0], ("range", "bytes=0-3")];
    assert_eq!(ask(&folder, "/style.css", &part).text(), "body");
    std::fs::write(folder.0.join("public/style.css.gz"), "made before").unwrap();
    std::fs::write(folder.0.join("public/style.css.br"), "smaller").unwrap();
    let ready = ask(&folder, "/style.css", &gzip);
    assert_eq!(
        (
            ready.text().as_str(),
            ready.header("content-encoding").as_str()
        ),
        ("made before", "gzip")
    );
    assert_eq!(ready.header("content-type"), "text/css; charset=utf-8");
    let both = ask(&folder, "/style.css", &[("accept-encoding", "gzip, br")]);
    assert_eq!(
        (
            both.text().as_str(),
            both.header("content-encoding").as_str()
        ),
        ("smaller", "br")
    );
}

#[test]
fn an_encoding_is_used_only_when_the_client_takes_it() {
    for (accepted, taken) in [
        ("gzip", true),
        ("deflate, GZIP;q=0.5", true),
        ("*", true),
        ("*;q=0", false),
        ("gzip;q=0, *", false),
        ("gzip; q=0.0", false),
        ("br", false),
        ("", false),
    ] {
        assert_eq!(accepts(accepted, "gzip"), taken, "{accepted}");
    }
}

#[test]
fn a_folder_that_is_not_there_is_named() {
    let missing = [
        Value::str("/nonexistent/public"),
        Value::str("GET"),
        Value::str("/"),
        Value::record(Vec::new()),
    ];
    assert_eq!(
        files(&missing).unwrap_err(),
        "cannot read /nonexistent/public: it does not exist"
    );
}
