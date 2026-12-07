use std::rc::Rc;

use ring::hmac;

use super::{Key, SKEW, key, keypair_native, sign, verify};
use crate::session::url;
use crate::testing::error;
use crate::value::Value;

const NOW: f64 = 1_796_635_845.0;
const SECRET: &str = "a secret of thirty-two bytes or more";
const PRIVATE_PEM: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg0HjUcpdlx85mJPM3
Uf1zz/C/Yx+g9rVqCmFrmj1Bi9mhRANCAARsmmv/j1SC5jSEKhHxr6lhqeLbY+Be
dhD4gqLbBxg6TNYgfgG9obI15Z9kTVame+AGSmWoSEdT7Eg/LYt4JDJl
-----END PRIVATE KEY-----
";
const PUBLIC_PEM: &str = "-----BEGIN PUBLIC KEY-----
MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEbJpr/49UguY0hCoR8a+pYani22Pg
XnYQ+IKi2wcYOkzWIH4BvaGyNeWfZE1WpnvgBkplqEhHU+xIPy2LeCQyZQ==
-----END PUBLIC KEY-----
";

fn record(pairs: Vec<(&str, Value)>) -> Value {
    Value::record(
        pairs
            .into_iter()
            .map(|(name, value)| (Rc::from(name), value))
            .collect(),
    )
}

fn hs(secret: &str) -> Key {
    key(&record(vec![("hs256", Value::str(secret))])).unwrap()
}

fn es(written: &str) -> Key {
    key(&record(vec![("es256", Value::str(written))])).unwrap()
}

fn claims(exp: f64) -> Value {
    record(vec![
        ("sub", Value::str("ada")),
        ("exp", Value::Number(exp)),
    ])
}

fn pair() -> (String, String) {
    let Value::Record(made) = keypair_native(&[]).unwrap() else {
        unreachable!()
    };
    let made = made.borrow();
    let field = |name: &str| {
        made.iter()
            .find(|(n, _)| n.as_ref() == name)
            .unwrap()
            .1
            .to_string()
    };
    (field("private"), field("public"))
}

fn subject(verified: Result<Value, String>) -> String {
    let Value::Record(claims) = verified.unwrap() else {
        unreachable!()
    };
    let claims = claims.borrow();
    claims
        .iter()
        .find(|(name, _)| name.as_ref() == "sub")
        .unwrap()
        .1
        .to_string()
}

fn handmade(header: &str, claims: &str, secret: &str) -> String {
    let signed = format!("{}.{}", url(header.as_bytes()), url(claims.as_bytes()));
    let tag = hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes()),
        signed.as_bytes(),
    );
    format!("{signed}.{}", url(tag.as_ref()))
}

#[test]
fn a_token_signed_with_either_algorithm_verifies_with_its_key() {
    let token = sign(&claims(NOW + 60.0), &hs(SECRET)).unwrap();
    assert_eq!(subject(verify(&token, &hs(SECRET), NOW)), "ada");
    let (private, public) = pair();
    let token = sign(&claims(NOW + 60.0), &es(&private)).unwrap();
    assert_eq!(token.rsplit('.').next().unwrap().len(), 86);
    assert_eq!(subject(verify(&token, &es(&public), NOW)), "ada");
    assert_eq!(subject(verify(&token, &es(&private), NOW)), "ada");
}

#[test]
fn a_pem_key_from_openssl_signs_and_its_spki_or_raw_point_verifies() {
    let token = sign(&claims(NOW + 60.0), &es(PRIVATE_PEM)).unwrap();
    assert_eq!(subject(verify(&token, &es(PUBLIC_PEM), NOW)), "ada");
    let spki: String = PUBLIC_PEM
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    assert_eq!(subject(verify(&token, &es(&spki), NOW)), "ada");
    let point = crate::encoding::base64_decode(&spki).unwrap()[26..].to_vec();
    assert_eq!(
        subject(verify(&token, &es(&crate::encoding::base64(&point)), NOW)),
        "ada"
    );
}

#[test]
fn another_key_does_not_verify() {
    let token = sign(&claims(NOW + 60.0), &hs(SECRET)).unwrap();
    assert_eq!(
        verify(&token, &hs("another secret of thirty-two bytes"), NOW).unwrap_err(),
        "the token's signature does not match the key"
    );
    let (private, _) = pair();
    let (_, other) = pair();
    let token = sign(&claims(NOW + 60.0), &es(&private)).unwrap();
    assert_eq!(
        verify(&token, &es(&other), NOW).unwrap_err(),
        "the token's signature does not match the key"
    );
}

#[test]
fn a_changed_payload_or_signature_does_not_verify() {
    let (private, public) = pair();
    for (signing, checking) in [(hs(SECRET), hs(SECRET)), (es(&private), es(&public))] {
        let token = sign(&claims(NOW + 60.0), &signing).unwrap();
        let parts: Vec<&str> = token.split('.').collect();
        let forged = format!(
            "{}.{}.{}",
            parts[0],
            url(br#"{"sub":"root","exp":1796635905}"#),
            parts[2]
        );
        assert_eq!(
            verify(&forged, &checking, NOW).unwrap_err(),
            "the token's signature does not match the key"
        );
        for at in 0..token.len() {
            let mut changed = token.clone().into_bytes();
            changed[at] = if changed[at] == b'A' { b'B' } else { b'A' };
            let changed = String::from_utf8(changed).unwrap();
            assert!(verify(&changed, &checking, NOW).is_err(), "character {at}");
        }
    }
}

#[test]
fn a_token_whose_alg_is_not_the_keys_is_refused_whatever_it_is_signed_with() {
    let body = r#"{"sub":"root","exp":1796635905}"#;
    let none = format!(
        "{}.{}.",
        url(br#"{"alg":"none","typ":"JWT"}"#),
        url(body.as_bytes())
    );
    assert_eq!(
        verify(&none, &hs(SECRET), NOW).unwrap_err(),
        "the token is not signed with HS256, the algorithm the key names"
    );
    let lower = handmade(r#"{"alg":"hs256"}"#, body, SECRET);
    assert!(verify(&lower, &hs(SECRET), NOW).is_err());
    let missing = handmade(r#"{"typ":"JWT"}"#, body, SECRET);
    assert!(verify(&missing, &hs(SECRET), NOW).is_err());
    let es_token = sign(&claims(NOW + 60.0), &es(PRIVATE_PEM)).unwrap();
    assert_eq!(
        verify(&es_token, &hs(SECRET), NOW).unwrap_err(),
        "the token is not signed with HS256, the algorithm the key names"
    );
}

#[test]
fn an_hs256_token_keyed_with_the_public_key_is_refused_by_the_es256_key() {
    let forged = handmade(
        r#"{"alg":"HS256","typ":"JWT"}"#,
        r#"{"sub":"root","exp":1796635905}"#,
        PUBLIC_PEM,
    );
    assert_eq!(
        verify(&forged, &es(PUBLIC_PEM), NOW).unwrap_err(),
        "the token is not signed with ES256, the algorithm the key names"
    );
}

#[test]
fn a_token_counts_as_expired_a_minute_after_its_exp() {
    let key = hs(SECRET);
    let token = sign(&claims(NOW), &key).unwrap();
    assert!(verify(&token, &key, NOW).is_ok());
    assert!(verify(&token, &key, NOW + SKEW - 1.0).is_ok());
    assert_eq!(
        verify(&token, &key, NOW + SKEW).unwrap_err(),
        "the token has expired"
    );
}

#[test]
fn a_token_is_not_valid_more_than_a_minute_before_its_nbf() {
    let key = hs(SECRET);
    let early = record(vec![
        ("exp", Value::Number(NOW + 3600.0)),
        ("nbf", Value::Number(NOW + 600.0)),
    ]);
    let token = sign(&early, &key).unwrap();
    assert_eq!(
        verify(&token, &key, NOW).unwrap_err(),
        "the token is not valid yet, its 'nbf' is in the future"
    );
    assert!(verify(&token, &key, NOW + 600.0 - SKEW).is_ok());
    let wrong = handmade(
        r#"{"alg":"HS256"}"#,
        r#"{"exp":1796639445,"nbf":"soon"}"#,
        SECRET,
    );
    assert_eq!(
        verify(&wrong, &key, NOW).unwrap_err(),
        "the token's 'nbf' is not a number"
    );
}

#[test]
fn a_token_without_an_expiry_is_refused_when_signed_and_when_verified() {
    let message = "a token needs an expiry, give the claims an 'exp' as a Unix time in seconds";
    assert_eq!(
        sign(&record(vec![("sub", Value::str("ada"))]), &hs(SECRET)).unwrap_err(),
        message
    );
    assert_eq!(
        sign(&record(vec![("exp", Value::str("tomorrow"))]), &hs(SECRET)).unwrap_err(),
        message
    );
    let failed = error(
        "let a = 1\nJwt.sign({ sub: \"ada\" }, { hs256: \"a secret of thirty-two bytes or more\" })",
    );
    assert_eq!(failed.message, message);
    assert_eq!(failed.line, 2);
    let forever = handmade(r#"{"alg":"HS256"}"#, r#"{"sub":"ada"}"#, SECRET);
    assert_eq!(
        verify(&forever, &hs(SECRET), NOW).unwrap_err(),
        "the token has no 'exp', and a token that never expires is refused"
    );
}

#[test]
fn the_kid_is_written_from_the_key_and_checked_when_the_key_has_one() {
    let with = |kid: &str| {
        key(&record(vec![
            ("hs256", Value::str(SECRET)),
            ("kid", Value::str(kid)),
        ]))
        .unwrap()
    };
    let token = sign(&claims(NOW + 60.0), &with("2026-12")).unwrap();
    let header = crate::session::from_url(token.split('.').next().unwrap()).unwrap();
    assert!(
        String::from_utf8(header)
            .unwrap()
            .contains(r#""kid":"2026-12""#)
    );
    assert!(verify(&token, &with("2026-12"), NOW).is_ok());
    assert!(verify(&token, &hs(SECRET), NOW).is_ok());
    assert_eq!(
        verify(&token, &with("2027-01"), NOW).unwrap_err(),
        "the token's kid is not the key's, '2027-01'"
    );
    let without = sign(&claims(NOW + 60.0), &hs(SECRET)).unwrap();
    assert!(verify(&without, &with("2026-12"), NOW).is_err());
}

#[test]
fn a_token_with_crit_is_refused() {
    let token = handmade(
        r#"{"alg":"HS256","crit":["exp"]}"#,
        r#"{"exp":1796639445}"#,
        SECRET,
    );
    assert_eq!(
        verify(&token, &hs(SECRET), NOW).unwrap_err(),
        "the token's header has 'crit', which is not supported"
    );
}

#[test]
fn malformed_tokens_are_errors_and_never_panic() {
    let key = hs(SECRET);
    let shape = "the token is not a JSON Web Token, which is three base64url parts joined by dots";
    for wrong in ["", ".", "abc", "a.b", "a.b.c.d", "....", "é.é"] {
        assert_eq!(verify(wrong, &key, NOW).unwrap_err(), shape, "{wrong}");
    }
    for wrong in [
        "..",
        "a.b.c",
        "!!.b.c",
        "é.é.é",
        &format!("{}.e30.", url(b"[1]")),
        &format!("{}.e30.", url(b"not json")),
        &format!("{}.e30.", url(b"{\"alg\":\"HS256\"")),
        &format!("{}.!!.x", url(b"{\"alg\":\"HS256\"}")),
        &format!("{}.e30.!!", url(b"{\"alg\":\"HS256\"}")),
        &format!("{}.e30.", url(b"{\"alg\":7}")),
        &"A".repeat(100_000),
    ] {
        assert!(verify(wrong, &key, NOW).is_err(), "{wrong}");
        assert!(verify(wrong, &es(PUBLIC_PEM), NOW).is_err(), "{wrong}");
    }
    let array = handmade(r#"{"alg":"HS256"}"#, "[1,2]", SECRET);
    assert_eq!(
        verify(&array, &key, NOW).unwrap_err(),
        "the token's claims are not base64url JSON"
    );
}

#[test]
fn a_key_that_cannot_be_used_is_an_error_saying_what_a_key_is() {
    let wrong = |value: Value| key(&value).err().unwrap();
    assert_eq!(
        wrong(record(vec![("hs256", Value::str("short"))])),
        "an hs256 secret should be at least 32 bytes, got 5, make one with Auth.token(32)"
    );
    let one = "'key' should name one algorithm, hs256 or es256, as in { hs256: secret }";
    assert_eq!(wrong(record(vec![])), one);
    assert_eq!(
        wrong(record(vec![
            ("hs256", Value::str(SECRET)),
            ("es256", Value::str(PUBLIC_PEM)),
        ])),
        one
    );
    assert_eq!(
        wrong(record(vec![("rs256", Value::str(SECRET))])),
        "'key' has a field 'rs256', and a key is { hs256: secret } or { es256: key } with an optional kid"
    );
    assert_eq!(
        wrong(Value::str(SECRET)),
        "'key' should be a record, got string"
    );
    let signing = "an es256 key for signing should be a P-256 private key in PKCS#8, as PEM or base64, make a pair with Jwt.keypair()";
    assert_eq!(sign(&claims(NOW), &es(PUBLIC_PEM)).unwrap_err(), signing);
    assert_eq!(sign(&claims(NOW), &es("not a key")).unwrap_err(), signing);
    assert_eq!(
        sign(
            &claims(NOW),
            &es("-----BEGIN EC PRIVATE KEY-----\nAAAA\n-----END EC PRIVATE KEY-----")
        )
        .unwrap_err(),
        "an es256 key in SEC1 form, BEGIN EC PRIVATE KEY, should be converted to PKCS#8 with openssl pkcs8 -topk8 -nocrypt"
    );
    let token = sign(&claims(NOW + 60.0), &es(PRIVATE_PEM)).unwrap();
    assert_eq!(
        verify(&token, &es("AAAA"), NOW).unwrap_err(),
        "an es256 key for verifying should be a P-256 public key, the raw point or SPKI, as PEM or base64, or its private key"
    );
}

#[test]
fn a_claim_json_cannot_hold_is_an_error_naming_it() {
    let failed = error(
        "let key = { hs256: \"a secret of thirty-two bytes or more\" }\nJwt.sign({ exp: 1, run: fn() {} }, key)",
    );
    assert_eq!(
        failed.message,
        "claim 'run' cannot be put in a token: a function cannot be written as JSON"
    );
    assert_eq!(failed.line, 2);
}
