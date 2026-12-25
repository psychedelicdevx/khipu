use std::rc::Rc;

use super::{appended, expired, http_date, line, parse};
use crate::value::Value;

fn options(pairs: Vec<(&str, Value)>) -> Value {
    Value::record(
        pairs
            .into_iter()
            .map(|(name, value)| (Rc::from(name), value))
            .collect(),
    )
}

#[test]
fn a_cookie_header_is_read_whatever_its_spacing_and_the_first_of_a_name_wins() {
    let found = parse(" a = 1 ;b=\"quoted\";; a=2;flag; =x ;c=; d=e=f");
    let found: Vec<(&str, &str)> = found
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(
        found,
        vec![("a", "1"), ("b", "quoted"), ("c", ""), ("d", "e=f")]
    );
    assert!(parse("").is_empty());
    assert_eq!(parse("x=%20y")[0].1, "%20y");
}

#[test]
fn an_http_date_is_the_imf_fixdate_of_rfc_9110() {
    assert_eq!(http_date(784_111_777), "Sun, 06 Nov 1994 08:49:37 GMT");
    assert_eq!(http_date(0), "Thu, 01 Jan 1970 00:00:00 GMT");
    assert_eq!(http_date(951_782_400), "Tue, 29 Feb 2000 00:00:00 GMT");
    assert_eq!(http_date(4_102_444_799), "Thu, 31 Dec 2099 23:59:59 GMT");
    for secs in [
        0,
        59,
        951_782_400,
        784_111_777,
        1_709_164_799,
        4_102_444_799,
    ] {
        assert_eq!(super::from_http_date(&http_date(secs)), Some(secs));
    }
    let old = super::from_http_date("Sunday, 06-Nov-94 08:49:37 GMT");
    assert_eq!(old, Some(784_111_777));
    for wrong in [
        "",
        "soon",
        "Sun, 06 Nov 1994",
        "Sun, 32 Nov 1994 08:49:37 GMT",
        "Sun, x Nov 1994 08:49:37 GMT",
    ] {
        assert_eq!(super::from_http_date(wrong), None, "{wrong}");
    }
}

#[test]
fn the_defaults_are_path_slash_secure_http_only_and_same_site_lax() {
    assert_eq!(
        line("id", "7", &options(vec![])).unwrap(),
        "id=7; Path=/; Secure; HttpOnly; SameSite=Lax"
    );
}

#[test]
fn every_attribute_is_rendered_in_one_order() {
    let all = options(vec![
        ("same_site", Value::str("strict")),
        ("http_only", Value::Bool(false)),
        ("secure", Value::Bool(false)),
        ("expires", Value::Number(784_111_777.0)),
        ("max_age", Value::Number(3600.0)),
        ("domain", Value::str("example.com")),
        ("path", Value::str("/app")),
    ]);
    assert_eq!(
        line("id", "7", &all).unwrap(),
        "id=7; Path=/app; Domain=example.com; Max-Age=3600; Expires=Sun, 06 Nov 1994 08:49:37 GMT; SameSite=Strict"
    );
    let none = options(vec![("same_site", Value::str("none"))]);
    assert_eq!(
        line("id", "7", &none).unwrap(),
        "id=7; Path=/; Secure; HttpOnly; SameSite=None"
    );
}

#[test]
fn a_character_rfc_6265_forbids_is_an_error_naming_the_cookie() {
    for (value, shown) in [
        ("a;b", "';'"),
        ("a,b", "','"),
        ("a b", "U+0020"),
        ("a\"b", "'\"'"),
        ("a\\b", "'\\'"),
        ("a\nb", "U+000A"),
        ("a\u{7f}b", "U+007F"),
        ("caf\u{e9}", "U+00E9"),
    ] {
        assert_eq!(
            line("id", value, &options(vec![])).unwrap_err(),
            format!(
                "cookie 'id' has a {shown} in its value, which RFC 6265 forbids and a browser would cut the value at"
            )
        );
    }
    for (name, shown) in [
        ("a=b", "'='"),
        ("a b", "U+0020"),
        ("a;b", "';'"),
        ("a/b", "'/'"),
    ] {
        assert_eq!(
            line(name, "1", &options(vec![])).unwrap_err(),
            format!("cookie name '{name}' has a {shown}, which RFC 6265 forbids in a name")
        );
    }
    assert_eq!(
        line("", "1", &options(vec![])).unwrap_err(),
        "a cookie needs a name, got an empty one"
    );
    assert_eq!(
        line("id", "1", &options(vec![("path", Value::str("/a;b"))])).unwrap_err(),
        "'path' has a ';' in it, which would end the cookie early"
    );
}

#[test]
fn same_site_none_without_secure_is_an_error() {
    let insecure = options(vec![
        ("same_site", Value::str("none")),
        ("secure", Value::Bool(false)),
    ]);
    assert_eq!(
        line("id", "7", &insecure).unwrap_err(),
        "cookie 'id' has same_site \"none\" without secure, which browsers reject"
    );
    let lax = options(vec![("secure", Value::Bool(false))]);
    assert_eq!(
        line("id", "7", &lax).unwrap(),
        "id=7; Path=/; HttpOnly; SameSite=Lax"
    );
}

#[test]
fn a_wrong_option_is_an_error_naming_it() {
    assert_eq!(
        line("id", "7", &options(vec![("httponly", Value::Bool(true))])).unwrap_err(),
        "a cookie has no option 'httponly', the options are path, domain, max_age, expires, secure, http_only, same_site"
    );
    assert_eq!(
        line("id", "7", &options(vec![("same_site", Value::str("Lax"))])).unwrap_err(),
        "'same_site' should be \"strict\", \"lax\" or \"none\", got \"Lax\""
    );
    assert_eq!(
        line("id", "7", &options(vec![("max_age", Value::Number(1.5))])).unwrap_err(),
        "'max_age' should be a whole number of seconds from 0 up, got 1.5"
    );
    assert_eq!(
        line("id", "7", &options(vec![("secure", Value::str("yes"))])).unwrap_err(),
        "'secure' should be true or false, got string"
    );
}

#[test]
fn each_cookie_set_adds_one_more_set_cookie_line() {
    let headers = options(vec![
        ("content-type", Value::str("text/plain")),
        ("set-cookie", Value::str("a=1")),
    ]);
    let once = appended(&headers, "b=2".to_string()).unwrap();
    let twice = appended(&once, "c=3".to_string()).unwrap();
    let Value::Record(record) = &twice else {
        panic!("not a record");
    };
    let record = record.borrow();
    assert_eq!(
        record.get("set-cookie").unwrap().to_string(),
        "[\"a=1\", \"b=2\", \"c=3\"]"
    );
    assert_eq!(
        record.get("content-type").unwrap().to_string(),
        "text/plain"
    );
    let Value::Record(first) = &headers else {
        panic!("not a record");
    };
    assert_eq!(first.borrow().get("set-cookie").unwrap().to_string(), "a=1");
}

#[test]
fn a_deletion_carries_the_options_the_cookie_was_set_with() {
    let set_with = options(vec![
        ("path", Value::str("/app")),
        ("secure", Value::Bool(false)),
        ("max_age", Value::Number(3600.0)),
        ("expires", Value::Number(784_111_777.0)),
    ]);
    assert_eq!(
        line("id", "", &expired(&set_with).unwrap()).unwrap(),
        "id=; Path=/app; Max-Age=0; HttpOnly; SameSite=Lax"
    );
}
