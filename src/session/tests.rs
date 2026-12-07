use std::rc::Rc;

use super::{Key, MAX_COOKIE, json, key, open, read, seal, seconds, written};
use crate::encoding::base64;
use crate::testing::error;
use crate::value::Value;

const NOW: u64 = 1_796_635_845;

fn numbered(n: u8) -> Key {
    key(&base64(&[n; 32])).unwrap()
}

fn record(pairs: Vec<(&str, Value)>) -> Value {
    Value::record(
        pairs
            .into_iter()
            .map(|(name, value)| (Rc::from(name), value))
            .collect(),
    )
}

fn cookie(value: &str) -> Value {
    record(vec![(
        "cookie",
        Value::str(&format!("theme=dark; session={value}")),
    )])
}

#[test]
fn a_sealed_record_opens_to_the_same_json_until_it_expires() {
    let one = numbered(1);
    let sealed = seal(&one, b"{\"user\":7}", NOW + 60, [9; 12]).unwrap();
    assert!(
        sealed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    );
    assert_eq!(
        open(&[one], &sealed, NOW).as_deref(),
        Some(&b"{\"user\":7}"[..])
    );
    let one = numbered(1);
    assert_eq!(
        open(&[one], &sealed, NOW + 59).as_deref(),
        Some(&b"{\"user\":7}"[..])
    );
    let one = numbered(1);
    assert_eq!(open(&[one], &sealed, NOW + 60), None);
}

#[test]
fn a_changed_character_anywhere_in_the_cookie_fails_to_open() {
    let keys = [numbered(1)];
    let sealed = seal(&keys[0], b"{\"user\":7}", NOW + 60, [9; 12]).unwrap();
    for at in 0..sealed.len() {
        let mut changed = sealed.clone().into_bytes();
        changed[at] = if changed[at] == b'A' { b'B' } else { b'A' };
        let changed = String::from_utf8(changed).unwrap();
        assert_eq!(open(&keys, &changed, NOW), None, "character {at}");
    }
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    assert_ne!(sealed.len() % 4, 0);
    let last = sealed.as_bytes()[sealed.len() - 1];
    let spare = ALPHABET[ALPHABET.iter().position(|c| *c == last).unwrap() ^ 1] as char;
    let respelled = format!("{}{spare}", &sealed[..sealed.len() - 1]);
    assert_eq!(open(&keys, &respelled, NOW), None);
    assert_eq!(open(&keys, &sealed[..sealed.len() - 1], NOW), None);
    assert_eq!(open(&keys, &format!("{sealed}A"), NOW), None);
    assert_eq!(open(&keys, "", NOW), None);
    assert_eq!(open(&keys, "not base64!", NOW), None);
}

#[test]
fn a_session_sealed_with_the_second_key_opens_only_while_that_key_is_kept() {
    let sealed = seal(&numbered(2), b"{}", NOW + 60, [3; 12]).unwrap();
    assert_eq!(
        open(&[numbered(1), numbered(2)], &sealed, NOW).as_deref(),
        Some(&b"{}"[..])
    );
    assert_eq!(open(&[numbered(1)], &sealed, NOW), None);
}

#[test]
fn a_key_is_32_bytes_of_base64_or_an_error_saying_how_to_make_one() {
    let error = "a session key should be 32 random bytes written in base64, make one with Session.key() and keep it in the program's configuration";
    for written in [
        base64(&[1; 16]),
        base64(&[1; 33]),
        "not base64!".to_string(),
        String::new(),
    ] {
        assert_eq!(key(&written).err().unwrap(), error);
    }
    assert!(key(&base64(&[1; 32])).is_ok());
}

#[test]
fn a_record_is_written_and_read_back_through_its_cookie() {
    let keys = [numbered(1)];
    let session = record(vec![
        ("user", Value::Number(7.0)),
        ("roles", Value::list(vec![Value::str("admin")])),
    ]);
    let line = written(&session, &record(vec![]), &keys[0], NOW).unwrap();
    assert!(line.starts_with("session="), "{line}");
    assert!(
        line.ends_with("; Path=/; Max-Age=86400; Secure; HttpOnly; SameSite=Lax"),
        "{line}"
    );
    let value = &line["session=".len()..line.find(';').unwrap()];
    let back = read(&keys, &cookie(value), NOW).unwrap();
    assert_eq!(back.to_string(), "{roles: [\"admin\"], user: 7}");
    assert_eq!(
        read(&keys, &cookie(value), NOW + 86_400)
            .unwrap()
            .to_string(),
        "{}"
    );
    let short = written(
        &session,
        &record(vec![("max_age", Value::Number(5.0))]),
        &keys[0],
        NOW,
    )
    .unwrap();
    assert!(short.contains("; Max-Age=5;"), "{short}");
    let value = &short["session=".len()..short.find(';').unwrap()];
    assert_eq!(
        read(&keys, &cookie(value), NOW + 5).unwrap().to_string(),
        "{}"
    );
}

#[test]
fn no_cookie_or_a_bad_one_reads_as_an_empty_record() {
    let keys = [numbered(1)];
    assert_eq!(read(&keys, &record(vec![]), NOW).unwrap().to_string(), "{}");
    assert_eq!(read(&[], &record(vec![]), NOW).unwrap().to_string(), "{}");
    assert_eq!(
        read(&keys, &cookie("garbage"), NOW).unwrap().to_string(),
        "{}"
    );
    let list = seal(&keys[0], b"[1]", NOW + 60, [1; 12]).unwrap();
    assert_eq!(read(&keys, &cookie(&list), NOW).unwrap().to_string(), "{}");
    assert_eq!(
        read(&[], &cookie("x"), NOW).unwrap_err(),
        "Session has no keys yet, give it them with Session.keys(...) before reading or writing a session"
    );
}

#[test]
fn a_cookie_over_4_kb_is_an_error_saying_how_big_it_was() {
    let big = record(vec![("note", Value::str(&"x".repeat(3000)))]);
    let error = written(&big, &record(vec![]), &numbered(1), NOW).unwrap_err();
    assert!(
        error.starts_with("the session cookie would be 4"),
        "{error}"
    );
    assert!(
        error.ends_with(&format!(
            " bytes, over the {MAX_COOKIE} a browser keeps, so keep large data on the server and only its id in the session"
        )),
        "{error}"
    );
    let fits = record(vec![("note", Value::str(&"x".repeat(2800)))]);
    assert!(
        written(&fits, &record(vec![]), &numbered(1), NOW)
            .unwrap()
            .len()
            <= MAX_COOKIE
    );
}

#[test]
fn a_value_json_cannot_hold_is_an_error_naming_the_field() {
    let program = "Session.keys([Session.key()])\nSession.write(Response.text(\"\"), { ok: true, handler: fn() {} }, {})";
    assert_eq!(
        error(program).message,
        "field 'handler' cannot be kept in a session: a function cannot be written as JSON"
    );
    assert_eq!(error(program).line, 2);
    assert_eq!(
        json(&Value::Number(1.0)).unwrap_err(),
        "'session' should be a record, got number"
    );
}

#[test]
fn the_cookie_options_still_apply_to_the_session_cookie() {
    let options = record(vec![
        ("same_site", Value::str("strict")),
        ("path", Value::str("/app")),
    ]);
    let line = written(&record(vec![]), &options, &numbered(1), NOW).unwrap();
    assert!(
        line.ends_with("; Path=/app; Max-Age=86400; Secure; HttpOnly; SameSite=Strict"),
        "{line}"
    );
    assert_eq!(
        written(
            &record(vec![]),
            &record(vec![("max_age", Value::Number(-1.0))]),
            &numbered(1),
            NOW
        )
        .unwrap_err(),
        "'max_age' should be a whole number of seconds from 0 up, got -1"
    );
}

#[test]
fn a_cookie_sealed_under_the_same_key_for_another_purpose_does_not_open() {
    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    let one = numbered(1);
    let digest = ring::digest::digest(&ring::digest::SHA256, &[1; 32]);
    let id: [u8; 4] = digest.as_ref()[..4].try_into().unwrap();
    let raw = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &[1; 32]).unwrap());
    let mut data = (NOW + 60).to_be_bytes().to_vec();
    data.extend_from_slice(b"{}");
    raw.seal_in_place_append_tag(
        Nonce::assume_unique_for_key([4; 12]),
        Aad::from(id),
        &mut data,
    )
    .unwrap();
    let forged = [&id[..], &[4; 12], &data].concat();
    let text = base64(&forged)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_");
    assert_eq!(open(&[one], &text, NOW), None);
}

#[test]
fn a_clock_before_1970_is_an_error_rather_than_a_time_every_cookie_is_valid_at() {
    let before = std::time::UNIX_EPOCH - std::time::Duration::from_secs(1);
    assert_eq!(
        seconds(before).unwrap_err(),
        "the clock reads before 1970, so a session's expiry cannot be checked"
    );
    assert_eq!(
        seconds(std::time::UNIX_EPOCH + std::time::Duration::from_secs(NOW)),
        Ok(NOW)
    );
}
