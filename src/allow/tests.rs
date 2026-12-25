#[cfg(unix)]
use std::fs::Permissions;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use super::{Given, plain};

fn given(text: &str) -> Given {
    Given::parse(text).unwrap()
}

#[test]
fn a_host_is_matched_whole_and_a_port_only_when_given() {
    let some = given("net=api.example.com,net=localhost:5432,net=[::1]:80");
    assert!(some.net("api.example.com", 443).is_ok());
    assert!(some.net("API.example.com.", 80).is_ok());
    assert!(some.net("localhost", 5432).is_ok());
    assert!(some.net("::1", 80).is_ok());
    assert!(some.net("[::1]", 80).is_ok());
    for (host, port) in [
        ("example.com", 443),
        ("evil-api.example.com", 443),
        ("api.example.com.evil.com", 443),
        ("localhost", 80),
        ("127.0.0.1", 5432),
        ("::1", 81),
    ] {
        assert_eq!(
            some.net(host, port).unwrap_err(),
            format!(
                "the program was not given net={}:{port}, --allow gives {}",
                plain(host),
                some.text
            )
        );
    }
    assert!(given("net=::1").net("::1", 9).is_ok());
    assert!(given("net").net("anywhere", 1).is_ok());
    assert!(given("serve=8080").serve(8080).is_ok());
    assert!(given("serve=8080").serve(80).is_err());
    assert!(given("env=HOME").env("HOME").is_ok());
    assert!(given("env=HOME").env("HOMES").is_err());
}

#[test]
fn nothing_is_given_that_is_not_named() {
    let none = given("none");
    assert!(none.net("localhost", 80).is_err());
    assert!(none.serve(8080).is_err());
    assert!(none.file("Cargo.toml").is_err());
    assert!(none.env("HOME").is_err());
    let one = given("net=localhost");
    assert!(one.serve(80).is_err() && one.file("x").is_err() && one.env("x").is_err());
}

#[test]
fn a_wrong_list_is_refused() {
    for (text, message) in [
        (
            "disk=x",
            "--allow takes net=<host>, serve=<port>, file=<folder>, env=<name> or none, got 'disk=x'",
        ),
        ("file=", "--allow file= names nothing after the '='"),
        (
            "net=a:b",
            "--allow net=a:b needs a port from 0 to 65535, got 'b'",
        ),
        (
            "net=a,none",
            "--allow takes net=<host>, serve=<port>, file=<folder>, env=<name> or none, got 'none'",
        ),
        (
            "",
            "--allow takes net=<host>, serve=<port>, file=<folder>, env=<name> or none, got ''",
        ),
    ] {
        assert_eq!(Given::parse(text).unwrap_err(), message);
    }
}

#[cfg(unix)]
#[test]
fn a_path_cannot_leave_its_folder() {
    let base = std::env::temp_dir().join(format!("khipu-allow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("data/deep")).unwrap();
    std::fs::create_dir_all(base.join("database")).unwrap();
    std::fs::write(base.join("secret"), "x").unwrap();
    std::fs::write(base.join("data/in"), "x").unwrap();
    std::os::unix::fs::symlink(base.join("secret"), base.join("data/link")).unwrap();
    std::os::unix::fs::symlink(base.join("new"), base.join("data/dangling")).unwrap();
    std::os::unix::fs::symlink(&base, base.join("data/up")).unwrap();
    std::os::unix::fs::symlink(base.join("data/in"), base.join("data/fine")).unwrap();
    let at = |path: &str| base.join(path).display().to_string();
    let some = given(&format!("file={}", at("data")));
    for path in [
        "data",
        "data/in",
        "data/new",
        "data/deep/../in",
        "data/new/deeper/file",
        "data/fine",
    ] {
        assert!(some.file(&at(path)).is_ok(), "{path}");
    }
    for path in [
        "secret",
        "database",
        "data/../secret",
        "data/link",
        "data/dangling",
        "data/up/secret",
        "data/up/new",
        "data/gone/../../secret",
        "data/..",
    ] {
        assert!(some.file(&at(path)).is_err(), "{path}");
    }
    assert!(some.file("").is_err());

    for path in [
        "data/link",
        "data/link/",
        "data/dangling",
        "data/new",
        "data/deep/.",
    ] {
        assert!(some.entry(&at(path)).is_ok(), "{path}");
    }
    for path in [
        "secret",
        "data/up/secret",
        "data/up/data2",
        "data/..",
        "database/..",
    ] {
        assert!(some.entry(&at(path)).is_err(), "{path}");
    }
    std::os::unix::fs::symlink(base.join("data"), base.join("outside")).unwrap();
    assert!(some.file(&at("outside")).is_ok());
    assert!(some.entry(&at("outside")).is_err());
    assert!(some.entry(&at("outside/in")).is_ok());

    std::os::unix::fs::symlink(".", base.join("data/self")).unwrap();
    let many = "self/".repeat(100);
    std::fs::create_dir_all(base.join("data/locked/deep")).unwrap();
    std::fs::set_permissions(base.join("data/locked"), Permissions::from_mode(0o0)).unwrap();
    for path in ["data/in/", "data/new/", "data/in/below", "data/a/b/c/d"] {
        assert!(some.file(&at(path)).is_ok(), "{path}");
    }
    for path in [
        "data/link/",
        "data/dangling/",
        "data/dangling//",
        "data/dangling/.",
        "data/dangling/below",
        &format!("data/{many}link"),
        &format!("data/{many}in"),
        &format!("data/{many}gone"),
        &format!("data/{}", "x".repeat(300)),
    ] {
        assert!(some.file(&at(path)).is_err(), "{path}");
    }
    if std::fs::read_dir(base.join("data/locked")).is_err() {
        assert!(some.file(&at("data/locked/deep")).is_err());
        assert!(some.file(&at("data/locked/new")).is_err());
    }
    std::fs::set_permissions(base.join("data/locked"), Permissions::from_mode(0o700)).unwrap();

    let one = given(&format!("file={}", at("data/later")));
    assert!(one.file(&at("data/later")).is_ok());
    assert!(one.file(&at("data/in")).is_err());
    std::fs::remove_dir_all(&base).unwrap();
}
