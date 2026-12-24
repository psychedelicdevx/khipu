use serde_json::Value as Json;

use super::{DEBUG, ERROR, INFO, WARN, asked, enabled, field, fields, request_id, stamp, written};
use crate::testing::error;
use crate::value::Value;

fn record(pairs: Vec<(&str, Value)>) -> Value {
    Value::record(
        pairs
            .into_iter()
            .map(|(name, value)| (std::rc::Rc::from(name), value))
            .collect(),
    )
}

fn line(
    time: &str,
    level: usize,
    message: &str,
    request: Option<&str>,
    fields: &[(String, Json)],
) -> String {
    let mut out = Vec::new();
    super::line(&mut out, time, level, message, request, &written(fields));
    String::from_utf8(out).unwrap()
}

#[test]
fn a_time_is_rfc_3339_in_utc_with_milliseconds() {
    assert_eq!(stamp(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(stamp(951_782_400_123), "2000-02-29T00:00:00.123Z");
    assert_eq!(stamp(1_796_635_845_007), "2026-12-07T09:30:45.007Z");
    assert_eq!(stamp(4_102_444_799_999), "2099-12-31T23:59:59.999Z");
}

#[test]
fn a_line_is_one_json_object_with_the_fields_after_the_four_of_its_own() {
    let written = line(
        "2026-12-07T09:30:45.007Z",
        WARN,
        "slow \"query\"\n",
        Some("abc-1"),
        &[field("ms", 12.5), field("table", "users")],
    );
    assert_eq!(
        written,
        "{\"time\":\"2026-12-07T09:30:45.007Z\",\"level\":\"warn\",\"message\":\"slow \\\"query\\\"\\n\",\"request\":\"abc-1\",\"ms\":12.5,\"table\":\"users\"}\n"
    );
    let parsed: Json = serde_json::from_str(&written).unwrap();
    assert_eq!(parsed["message"], "slow \"query\"\n");
    let outside = line("t", ERROR, "m", None, &[]);
    assert_eq!(
        outside,
        "{\"time\":\"t\",\"level\":\"error\",\"message\":\"m\"}\n"
    );
}

#[test]
fn the_line_of_a_request_has_the_bytes_that_json_values_give() {
    let mut state = 53u64;
    let mut below = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    for turn in 0..20_000 {
        let mut texts = [0, 1].map(|_| {
            let length = if turn % 1000 == 0 { 9000 } else { below(40) };
            (0..length)
                .map(|_| match below(4) {
                    0 => char::from(below(0x30) as u8),
                    1 => ['"', '\\', '/', '\u{7f}', '\u{2028}', '\u{fffd}'][below(6) as usize],
                    2 => char::from_u32(below(0x11_0000) as u32).unwrap_or('x'),
                    _ => char::from(b'a' + below(26) as u8),
                })
                .collect::<String>()
        });
        let [method, path] = &mut texts;
        let status = below(1000) as u16;
        let size = below(40);
        let ms = below(1 << size) as f64 / 1e3;
        let mut fields = asked(method, path);
        super::answered(&mut fields, status, ms);
        assert_eq!(
            String::from_utf8(fields).unwrap(),
            format!(
                ",\"method\":{},\"path\":{},\"status\":{},\"ms\":{}",
                Json::from(method.as_str()),
                Json::from(path.as_str()),
                Json::from(status),
                Json::from(ms)
            )
        );
    }
}

#[test]
fn field_values_are_written_as_json_writes_them() {
    let written = fields(&record(vec![
        ("n", Value::Number(3.0)),
        ("ok", Value::Bool(true)),
        ("nothing", Value::None),
        ("list", Value::list(vec![Value::str("a")])),
        ("inner", record(vec![("x", Value::Number(1.5))])),
    ]))
    .unwrap();
    let text = line("t", INFO, "m", None, &written);
    assert!(
        text.ends_with(
            ",\"n\":3,\"ok\":true,\"nothing\":null,\"list\":[\"a\"],\"inner\":{\"x\":1.5}}\n"
        ),
        "{text}"
    );
}

#[test]
fn a_field_named_like_one_of_the_four_is_an_error_naming_it() {
    for name in ["time", "level", "message", "request"] {
        assert_eq!(
            fields(&record(vec![(name, Value::Number(1.0))])).unwrap_err(),
            format!("field '{name}' is one Log writes itself, so give it another name")
        );
    }
    assert_eq!(
        fields(&Value::Number(1.0)).unwrap_err(),
        "'fields' should be a record, got number"
    );
}

#[test]
fn a_function_or_channel_in_a_field_is_an_error_naming_the_field() {
    let program = "Log.info(\"x\", { ok: 1, handler: fn() {} })";
    assert_eq!(
        error(program).message,
        "field 'handler' cannot be logged: a function cannot be written as JSON"
    );
    assert_eq!(
        error("Log.warn(\"x\", { queue: channel() })").message,
        "field 'queue' cannot be logged: a channel cannot be written as JSON"
    );
}

#[test]
fn a_line_below_the_level_still_has_its_arguments_checked() {
    assert_eq!(
        error("Log.debug(\"x\", { level: 1 })").message,
        "field 'level' is one Log writes itself, so give it another name"
    );
    assert_eq!(
        error("Log.debug(\"x\", { f: fn() {} })").message,
        "field 'f' cannot be logged: a function cannot be written as JSON"
    );
}

#[test]
fn the_level_names_are_checked() {
    assert_eq!(
        error("Log.level(\"verbose\")").message,
        "Log.level needs debug, info, warn or error, got 'verbose'"
    );
}

#[test]
fn lines_below_the_level_are_not_written() {
    assert!(!enabled(DEBUG));
    assert!(enabled(INFO) && enabled(WARN) && enabled(ERROR));
    super::LOWEST.store(ERROR, std::sync::atomic::Ordering::Relaxed);
    let (info, error) = (enabled(INFO), enabled(ERROR));
    super::LOWEST.store(INFO, std::sync::atomic::Ordering::Relaxed);
    assert!(!info && error);
}

#[test]
fn a_request_id_is_the_one_offered_when_well_formed_or_sixteen_hex_digits() {
    assert_eq!(&*request_id(Some("abc-123-XYZ")), "abc-123-XYZ");
    let longest = "a".repeat(64);
    assert_eq!(&*request_id(Some(&longest)), longest);
    for refused in [None, Some(""), Some("has space"), Some("a_b"), Some("é")] {
        let minted = request_id(refused);
        assert_eq!(minted.len(), 16, "{refused:?}");
        assert!(minted.bytes().all(|b| b.is_ascii_hexdigit()), "{minted}");
    }
    assert_eq!(request_id(Some(&"a".repeat(65))).len(), 16);
    assert_ne!(request_id(None), request_id(None));
}

#[test]
fn minted_request_ids_differ_across_batches_and_threads() {
    let mint = || (0..100).map(|_| request_id(None)).collect::<Vec<_>>();
    let threads: Vec<_> = (0..4).map(|_| std::thread::spawn(mint)).collect();
    let mut ids = mint();
    for thread in threads {
        ids.extend(thread.join().unwrap());
    }
    let distinct: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(distinct.len(), 500);
}
