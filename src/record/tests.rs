use super::{OWN, SHOWN, TAKEN, decode, encode};
use crate::value::Value;

const FREE: &[&str] = &[
    "len",
    "push",
    "range",
    "keys",
    "assert",
    "assert_eq",
    "channel",
    "upper#",
    "lower#",
    "trim#",
    "split#",
    "chars#",
    "contains#",
    "starts_with#",
    "ends_with#",
    "replace#",
    "escape_html#",
    "index_of#",
    "slice#",
    "repeat#",
    "to_number#",
    "to_string#",
    "pop#",
    "insert#",
    "remove#",
    "join#",
    "reversed#",
    "sorted#",
    "sort_by_keys#",
    "concat#",
    "math#",
    "math2#",
    "sum#",
    "min#",
    "max#",
    "first#",
    "last#",
    "lines#",
    "bytes_text#",
    "string_bytes#",
    "bytes_from#",
    "contract#",
    "show#",
    "range#",
    "turns#",
    "after#",
    "each#",
    "key#",
    "websocket_request#",
    "websocket_protocols#",
    "match_path#",
    "json_parse#",
    "json_stringify#",
    "log_level#",
    "log_requests#",
    "metrics#",
    "metrics_buckets#",
    "metrics_requests#",
    "metrics_expose#",
    "metrics_route#",
    "cookie_parse#",
    "cookie_set#",
    "cookie_delete#",
    "session_keys#",
    "auth_verify#",
    "auth_equal#",
    "auth_bearer#",
    "limit_address#",
    "time_at#",
    "whole#",
    "order#",
    "trim_start#",
    "trim_end#",
    "split_limit#",
    "words#",
    "count#",
    "last_index_of#",
    "padding#",
    "title#",
    "made_of#",
    "codes#",
    "from_code#",
    "graphemes#",
    "reversed_text#",
    "natural_key#",
    "distance#",
    "wrap#",
    "dedent#",
    "slug#",
    "round_to#",
    "format_number#",
    "to_base#",
    "parse_base#",
    "seeded#",
    "merge#",
    "without#",
    "big#",
    "big_of#",
    "big_parse#",
    "big_power#",
    "big_power_mod#",
    "decimal#",
    "decimal_of#",
    "decimal_parse#",
    "decimal_divide#",
    "decimal_format#",
    "time_on#",
    "time_move#",
    "time_start#",
    "time_days#",
    "time_text#",
    "time_http#",
    "time_parse#",
    "duration_text#",
    "duration_parse#",
];

#[test]
fn every_native_function_is_recorded_or_known_to_need_no_recording() {
    let natives: Vec<&str> = crate::value::NATIVES
        .iter()
        .chain(crate::stdlib::NATIVES.iter())
        .chain(crate::ranges::NATIVES.iter())
        .chain(crate::http::NATIVES.iter())
        .chain(crate::db::NATIVES.iter())
        .chain(crate::log::NATIVES.iter())
        .chain(crate::metrics::NATIVES.iter())
        .chain(crate::cookie::NATIVES.iter())
        .chain(crate::session::NATIVES.iter())
        .chain(crate::auth::NATIVES.iter())
        .chain(crate::jwt::NATIVES.iter())
        .chain(crate::limit::NATIVES.iter())
        .chain(crate::process::NATIVES.iter())
        .chain(crate::files::NATIVES.iter())
        .chain(crate::time::NATIVES.iter())
        .chain(crate::lists::NATIVES)
        .chain(crate::text::NATIVES)
        .chain(crate::number::NATIVES)
        .chain(crate::records::NATIVES)
        .chain(crate::bigint::NATIVES)
        .chain(crate::decimal::NATIVES)
        .map(|native| native.name)
        .filter(|name| ![&TAKEN[..], &SHOWN, &OWN].concat().contains(name))
        .collect();
    assert_eq!(natives, FREE);
}

#[test]
fn a_value_comes_back_as_it_was() {
    let value = Value::list(vec![
        Value::None,
        Value::Bool(true),
        Value::Number(0.1 + 0.2),
        Value::Number(-0.0),
        Value::Number(f64::NEG_INFINITY),
        Value::Number(5e-324),
        Value::str("a \"line\"\nÃ¼ \u{1f600}\0"),
        Value::Bytes(std::rc::Rc::new(vec![0, 255, 10])),
        Value::record(vec![
            ("number".into(), Value::str("1")),
            ("b".into(), Value::list(Vec::new())),
        ]),
    ]);
    let text = encode(&value).unwrap().to_string();
    let back = decode(&serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(format!("{value:?}"), format!("{back:?}"));
}
