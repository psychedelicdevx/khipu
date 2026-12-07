use argon2::Params;

use std::rc::Rc;

use super::{bearer, equal, hash, hash_with, token, verify};
use crate::testing::{boolean, error};
use crate::value::Value;

const NOW: f64 = 1_796_635_845.0;
const SECRET: &str = "a secret of thirty-two bytes or more";

#[test]
fn a_hashed_password_verifies_and_another_does_not() {
    let stored = hash("correct horse").unwrap();
    assert_eq!(verify("correct horse", &stored), Ok(true));
    assert_eq!(verify("correct hors", &stored), Ok(false));
    assert_eq!(verify("", &stored), Ok(false));
    assert_ne!(hash("correct horse").unwrap(), stored);
}

#[test]
fn a_hash_is_a_phc_string_with_the_parameters_and_a_sixteen_byte_salt() {
    let stored = hash("pw").unwrap();
    let parts: Vec<&str> = stored.split('$').collect();
    assert_eq!(
        parts[..5],
        ["", "argon2id", "v=19", "m=19456,t=2,p=1", parts[4]]
    );
    assert_eq!(parts.len(), 6);
    assert_eq!(parts[4].len(), 22);
    assert_eq!(parts[5].len(), 43);
}

#[test]
fn a_changed_hash_or_parameter_does_not_verify() {
    let stored = hash("pw").unwrap();
    let mut changed = stored.clone().into_bytes();
    let last = changed.len() - 2;
    changed[last] = if changed[last] == b'A' { b'B' } else { b'A' };
    assert_eq!(
        verify("pw", &String::from_utf8(changed).unwrap()),
        Ok(false)
    );
    assert_eq!(verify("pw", &stored.replace("t=2", "t=3")), Ok(false));
}

#[test]
fn a_hash_made_with_raised_parameters_still_verifies() {
    let raised = Params::new(32 * 1024, 3, 2, None).unwrap();
    let stored = hash_with("pw", raised).unwrap();
    assert!(stored.contains("$m=32768,t=3,p=2$"));
    assert_eq!(verify("pw", &stored), Ok(true));
    assert_eq!(verify("pw2", &stored), Ok(false));
}

#[test]
fn a_string_that_is_not_a_password_hash_is_an_error() {
    let message = "'hash' should be a password hash made by Auth.hash, a string like $argon2id$v=19$m=19456,t=2,p=1$salt$hash";
    for wrong in [
        "",
        "hunter2",
        "$argon2id$v=19$m=19456,t=2,p=1",
        "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0",
    ] {
        assert_eq!(verify("pw", wrong).unwrap_err(), message, "{wrong}");
    }
    assert_eq!(
        verify(
            "pw",
            "$pbkdf2-sha256$i=1000$c2FsdHNhbHRzYWx0$Y2hlY2tjaGVja2NoZWNrY2hlY2tjaGVja2NoZWNrY2g"
        )
        .unwrap_err(),
        "'hash' was made with pbkdf2-sha256, and Auth.verify checks only argon2id"
    );
    assert_eq!(
        verify(
            "pw",
            &hash("pw").unwrap().replacen("argon2id", "argon2i", 1)
        )
        .unwrap_err(),
        "'hash' was made with argon2i, and Auth.verify checks only argon2id"
    );
}

#[test]
fn a_hash_asking_for_more_than_the_limit_is_refused_before_any_work() {
    let stored = hash("pw").unwrap();
    assert_eq!(
        verify("pw", &stored.replace("m=19456", "m=4194304")).unwrap_err(),
        "'hash' asks for m=4194304,t=2,p=1, over the most Auth.verify will spend, m=65536,t=16,p=8"
    );
    assert!(verify("pw", &stored.replace("m=19456", "m=65537")).is_err());
    assert_eq!(
        verify("pw", &stored.replace("m=19456", "m=65536")),
        Ok(false)
    );
    assert!(verify("pw", &stored.replace("t=2", "t=4000000")).is_err());
    assert!(verify("pw", &stored.replace("p=1", "p=64")).is_err());
}

#[test]
fn a_token_is_base64url_of_the_bytes_asked_for_and_never_repeats() {
    for (bytes, length) in [(16, 22), (32, 43), (64, 86)] {
        let made = token(&Value::Number(f64::from(bytes))).unwrap();
        assert_eq!(made.len(), length);
        assert!(
            made.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
    }
    let many: std::collections::HashSet<String> = (0..1000)
        .map(|_| token(&Value::Number(16.0)).unwrap())
        .collect();
    assert_eq!(many.len(), 1000);
}

#[test]
fn a_token_outside_sixteen_to_sixty_four_bytes_is_an_error() {
    for wrong in [15.0, 65.0, 16.5, -1.0] {
        assert_eq!(
            token(&Value::Number(wrong)).unwrap_err(),
            format!("'bytes' should be a whole number from 16 to 64, got {wrong}")
        );
    }
    let failed = error("let a = 1\nAuth.token(8)");
    assert_eq!(
        failed.message,
        "'bytes' should be a whole number from 16 to 64, got 8"
    );
    assert_eq!(failed.line, 2);
}

#[test]
fn equal_is_true_only_for_the_same_string() {
    assert!(equal("s3cret-token", "s3cret-token"));
    assert!(equal("", ""));
    assert!(!equal("s3cret-token", "s3cret-tokeN"));
    assert!(!equal("s3cret-token", "s3cret-token-and-more"));
    assert!(!equal("", "a"));
}

fn record(pairs: Vec<(&str, Value)>) -> Value {
    Value::record(
        pairs
            .into_iter()
            .map(|(name, value)| (Rc::from(name), value))
            .collect(),
    )
}

fn authorization(value: &str) -> Value {
    record(vec![("authorization", Value::str(value))])
}

fn signed(exp: f64) -> String {
    let claims = record(vec![
        ("sub", Value::str("ada")),
        ("exp", Value::Number(exp)),
    ]);
    crate::jwt::sign(&claims, &key()).unwrap()
}

fn key() -> crate::jwt::Key {
    crate::jwt::key(&record(vec![("hs256", Value::str(SECRET))])).unwrap()
}

#[test]
fn a_bearer_header_with_a_good_token_gives_its_claims() {
    let token = signed(NOW + 60.0);
    for header in [
        format!("Bearer {token}"),
        format!("bearer {token}"),
        format!("  Bearer   {token}  "),
    ] {
        let Value::Record(claims) = bearer(&authorization(&header), &key(), NOW).unwrap() else {
            unreachable!()
        };
        assert_eq!(claims.borrow().len(), 2, "{header}");
    }
    let shouted = record(vec![(
        "Authorization",
        Value::str(&format!("Bearer {token}")),
    )]);
    assert!(bearer(&shouted, &key(), NOW).is_ok());
}

#[test]
fn a_missing_malformed_or_expired_bearer_header_says_why() {
    let token = signed(NOW + 60.0);
    assert_eq!(
        bearer(&record(vec![]), &key(), NOW).unwrap_err(),
        "the request has no authorization header"
    );
    let scheme = "the authorization header is not 'Bearer <token>'";
    for wrong in [
        "",
        "Bearer",
        &format!("Basic {token}"),
        &format!("Bearer{token}"),
        &token,
    ] {
        assert_eq!(
            bearer(&authorization(wrong), &key(), NOW).unwrap_err(),
            scheme,
            "{wrong}"
        );
    }
    assert_eq!(
        bearer(&authorization("Bearer not.a.token"), &key(), NOW).unwrap_err(),
        "the token's header is not base64url JSON"
    );
    assert_eq!(
        bearer(
            &authorization(&format!("Bearer {token}")),
            &key(),
            NOW + 120.0
        )
        .unwrap_err(),
        "the token has expired"
    );
}

#[test]
fn auth_bearer_gives_the_claims_or_an_empty_record_a_handler_answers_401_for() {
    assert!(boolean(
        r#"let key = { hs256: "a secret of thirty-two bytes or more" }
let token = Jwt.sign({ sub: "ada", exp: Process.now() + 60 }, key)
fn asking(header: string) -> Request {
    return Request { method: "GET", path: "/me", query: "", query_params: {}, headers: { authorization: header }, body: "", bytes: bytes([]) }
}
let good = Auth.bearer(asking("Bearer ${token}"), key)
let stale = Jwt.sign({ sub: "ada", exp: Process.now() - 120 }, key)
good.sub == "ada" && Auth.bearer(asking("Bearer ${stale}"), key) == {} && Auth.bearer(asking("Basic ${token}"), key) == {} && Auth.bearer(asking("Bearer ${token}x"), key) == {}"#
    ));
    let failed = error(
        "let request = Request { method: \"GET\", path: \"/\", query: \"\", query_params: {}, headers: {}, body: \"\", bytes: bytes([]) }\nAuth.bearer(request, { hs256: \"short\" })",
    );
    assert_eq!(
        failed.message,
        "an hs256 secret should be at least 32 bytes, got 5, make one with Auth.token(32)"
    );
    assert_eq!(failed.line, 2);
}
