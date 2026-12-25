use crate::testing::{boolean, error, string};

#[test]
fn hashes_are_those_of_the_standards() {
    assert_eq!(
        string("Hash.sha256(\"abc\")"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        string("Hash.sha512(\"abc\".to_bytes()).slice(0, 32)"),
        "ddaf35a193617abacc417349ae204131"
    );
    assert_eq!(
        string("Hash.unsafe_sha1(\"abc\")"),
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    let ask = "\"Jefe\", \"what do ya want for nothing?\"";
    assert_eq!(
        string(&format!("Hash.hmac(\"sha256\", {ask})")),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert_eq!(
        string(&format!("Hash.hmac(\"unsafe_sha1\", {ask})")),
        "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
    );
}

#[test]
fn pieces_give_the_hash_of_the_whole_and_finish_can_be_asked_again() {
    assert!(boolean(
        "let hash = Hash.start(\"sha256\")
hash.add(\"a\")
let first = hash.finish()
hash.add(\"b\".to_bytes())
hash.add(\"c\")
first == Hash.sha256(\"a\") && hash.finish() == Hash.sha256(\"abc\") && hash.finish() == hash.finish()"
    ));
    assert!(boolean(
        "let hash = Hash.start_hmac(\"sha512\", \"key\")
hash.add(\"ab\")
hash.add(\"c\")
hash.finish() == Hash.hmac(\"sha512\", \"key\", \"abc\")"
    ));
}

#[test]
fn a_hash_nobody_holds_any_more_is_forgotten() {
    let id = |source: &str| crate::testing::number(source) as u64;
    let gone = id("let hash = Hash.start(\"sha256\")\nhash.id");
    let mut left = super::open();
    for _ in 0..500 {
        if !left.contains(&gone) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        left = super::open();
    }
    panic!("hash {gone} is still kept");
}

#[test]
fn a_file_is_hashed_in_pieces() {
    let path = std::env::temp_dir().join(format!("khipu-hash-{}", std::process::id()));
    std::fs::write(&path, "x".repeat(200_000)).unwrap();
    let path = path.display();
    assert!(boolean(&format!(
        "Hash.file(\"sha256\", \"{path}\") == Hash.sha256(\"x\".repeat(200000))"
    )));
    std::fs::remove_file(path.to_string()).unwrap();
    assert_eq!(
        error("Hash.file(\"sha256\", \"/no/such/file\")").message,
        "cannot read /no/such/file: it does not exist"
    );
}

#[test]
fn what_cannot_be_hashed_is_named() {
    for (source, message) in [
        ("Hash.sha256(7)", "Hash needs a string or bytes, got number"),
        (
            "Hash.hmac(\"sha256\", 7, \"a\")",
            "the key of Hash needs a string or bytes, got number",
        ),
        (
            "Hash.hmac(\"md5\", \"k\", \"a\")",
            "Hash needs sha256, sha512 or unsafe_sha1 as its algorithm, got md5",
        ),
        (
            "Hash.hmac(\"sha256\", none, \"a\")",
            "the key of Hash needs a string or bytes, got none",
        ),
        (
            "Hash { id: 0, owner: channel() }.finish()",
            "this Hash should be made by Hash.start",
        ),
    ] {
        let error = error(&format!("\n{source}"));
        assert_eq!((error.line, error.message.as_str()), (2, message));
        assert_eq!(crate::codes::code(message, "runtime"), Some("K402"));
    }
}

#[test]
fn random_uuids_differ_and_timed_ones_come_in_order() {
    assert!(boolean(
        "let a = Uuid.v4()
Uuid.is_valid(a) && Uuid.version(a) == 4 && a != Uuid.v4()"
    ));
    assert!(boolean(
        "let made = range(5000).map(fn(n: number) -> string { return Uuid.v7() })
let at = Process.now()
let millis = 0
for byte in range(6) {
    millis = millis * 256 + (Hex.decode(made[0].replace(\"-\", \"\").slice(byte * 2, byte * 2 + 2)) ?? bytes([0]))[0]
}
made.sorted() == made && made.all(fn(id: string) -> bool { return Uuid.version(id) == 7 }) && Math.abs(at - millis / 1000) < 60"
    ));
}
