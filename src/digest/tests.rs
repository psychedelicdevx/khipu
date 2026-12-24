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
