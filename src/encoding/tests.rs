use super::{Url, base64, base64_decode, percent_decode};
use crate::testing::{boolean, error, string};

#[test]
fn encodes_base64() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar!"), "Zm9vYmFyIQ==");
}

#[test]
fn decodes_base64() {
    for text in [&b""[..], b"f", b"fo", b"foo", b"foobar!"] {
        assert_eq!(base64_decode(&base64(text)).unwrap(), text);
    }
    assert_eq!(base64_decode("Zm9v!"), None);
}

#[test]
fn decodes_percent_escapes_and_plus_signs() {
    assert_eq!(percent_decode("hello+world"), "hello world");
    assert_eq!(percent_decode("a%20b%3Dc%C3%A9"), "a b=cé");
    assert_eq!(percent_decode("%zz%4%"), "%zz%4%");
}

#[test]
fn base64_has_two_alphabets_and_padding_or_none() {
    assert!(boolean(
        "let data = bytes([251, 255, 254, 1])
let ways = [Base64.encode(data), Base64.encode_url(data), Base64.encode_with(data, { padding: false }), Base64.encode_with(data, { url: true, padding: true })]
ways == [\"+//+AQ==\", \"-__-AQ\", \"+//+AQ\", \"-__-AQ==\"] && Base64.decode(ways[0]) == data && Base64.decode(ways[2]) == data && Base64.decode_url(ways[1]) == data && Base64.decode_url(ways[3]) == data"
    ));
    assert_eq!(
        error("Base64.encode_with(\"a\", { pad: false })").message,
        "'options' should have only url and padding, got pad"
    );
    assert_eq!(
        error("Base64.encode_with(\"a\", { url: 1 })").message,
        "'url' should be true or false, got 1"
    );
    assert_eq!(
        error("Base64.encode(1)").message,
        "Base64.encode needs a string or bytes, got number"
    );
}

#[test]
fn only_text_that_an_encoder_writes_is_decoded() {
    for wrong in [
        "Zm9v!", "Zg=", "Zg===", "Zh==", "Z", "Zm9v=", "Zm 9v", "Zm9v\\n", "=", "-_8=",
    ] {
        assert!(
            boolean(&format!("Base64.decode(\"{wrong}\") == none")),
            "{wrong}"
        );
    }
    assert!(boolean("Base64.decode_url(\"+/8\") == none"));
    assert!(boolean("Base64.decode(\"\") == bytes([])"));
    for wrong in ["0", "0g", "+1", "é"] {
        assert!(boolean(&format!("Hex.decode(\"{wrong}\") == none")));
    }
    assert!(boolean(
        "Hex.decode(\"00fF\") == bytes([0, 255]) && Hex.encode(bytes([0, 255])) == \"00ff\""
    ));
}

#[test]
fn a_url_comes_apart_and_together_again() {
    for (text, shown) in [
        (
            "https://ada:pw@Khipu.dev:8080/a/b%20c?q=1&q=2#top",
            "https|ada|pw|khipu.dev|8080|/a/b%20c|q=1&q=2|top",
        ),
        ("http://khipu.dev", "http|-|-|khipu.dev|-||-|-"),
        ("http://khipu.dev?", "http|-|-|khipu.dev|-|||-"),
        ("http://a@b@c/", "http|a@b|-|c|-|/|-|-"),
        ("HTTP://[::1]:80/", "http|-|-|[::1]|80|/|-|-"),
        ("file:///etc/hosts", "file|-|-||-|/etc/hosts|-|-"),
        ("mailto:ada@khipu.dev", "mailto|-|-||-|ada@khipu.dev|-|-"),
        ("https://khipu.dev/#a?b", "https|-|-|khipu.dev|-|/|-|a?b"),
    ] {
        let url = Url::parse(text).unwrap();
        let maybe = |part: &Option<String>| part.clone().unwrap_or("-".into());
        let parts = [
            url.scheme.clone(),
            maybe(&url.user),
            maybe(&url.password),
            url.host.clone(),
            url.port.map_or("-".into(), |port| port.to_string()),
            url.path.clone(),
            maybe(&url.query),
            maybe(&url.fragment),
        ];
        assert_eq!(parts.join("|"), shown, "{text}");
        if url.check().is_ok() {
            assert_eq!(Url::parse(&url.build()), Some(url), "{text}");
        } else {
            assert!(text.contains("a@b@c"), "{text}");
        }
    }
}

#[test]
fn text_that_is_no_url_gives_none() {
    for wrong in [
        "",
        "/docs",
        "khipu.dev",
        "://khipu.dev",
        "1a://khipu.dev",
        "http://khipu.dev:port/",
        "http://khipu.dev:70000/",
        "http://khipu.dev:+80/",
        "http://a b/",
        "http://khipu.dev/a b",
        "http://khipu.dev\\@evil.com/",
        "http://[::1/",
        "http://[::1]x/",
        "http://::1/",
        "http://user@/",
        "http://:80/",
    ] {
        assert_eq!(Url::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn a_part_that_would_change_the_url_is_refused() {
    for (fields, message) in [
        (
            "host: \"a.com\", path: \"/a?b\"",
            "'path' should have '?' encoded with Url.encode, got '/a?b'",
        ),
        (
            "host: \"a.com\", path: \"/a b\"",
            "'path' should have ' ' encoded with Url.encode, got '/a b'",
        ),
        (
            "host: \"a.com/x\", path: \"\"",
            "'host' should be a host name or an address, got 'a.com/x'",
        ),
        (
            "host: \"a.com\", path: \"b\"",
            "'path' should start with / after a host, got 'b'",
        ),
        (
            "host: \"a.com\", path: \"\", port: 0.5",
            "'port' should be a whole number from 0 to 65535, got 0.5",
        ),
        (
            "host: \"\", path: \"/\", port: 80",
            "'host' should not be empty beside a user or a port",
        ),
        (
            "host: \"a.com\", path: \"\", user: \"a@b\"",
            "'user' should have '@' encoded with Url.encode, got 'a@b'",
        ),
        (
            "host: \"a.com\", path: \"\", password: \"b\"",
            "'password' should not be given without a user",
        ),
    ] {
        let error = error(&format!(
            "\nUrl {{ scheme: \"http\", {fields} }}.to_string()"
        ));
        assert_eq!((error.line, error.message.as_str()), (2, message));
        assert_eq!(crate::codes::code(message, "runtime"), Some("K402"));
    }
    assert_eq!(
        error("Url { scheme: \"a b\", host: \"\", path: \"\" }.to_string()").message,
        "'scheme' should be a name such as https, got 'a b'"
    );
}

#[test]
fn text_survives_a_url_and_a_query_keeps_its_order_and_repeats() {
    assert!(boolean(
        "let text = \"a b/ç&=+%~\"
Url.decode(Url.encode(text)) == text && Url.encode(text) == \"a%20b%2F%C3%A7%26%3D%2B%25~\""
    ));
    for wrong in ["%", "%4", "%zz", "%ff", "a%C3"] {
        assert!(boolean(&format!("Url.decode(\"{wrong}\") == none")));
    }
    assert_eq!(
        string("\"${Url.parse_query(\"b=1&a=x+y&&b=%26&c&=d\")}\""),
        "[[\"b\", \"1\"], [\"a\", \"x y\"], [\"b\", \"&\"], [\"c\", \"\"], [\"\", \"d\"]]"
    );
    assert!(boolean(
        "let pairs = [[\"b\", \"1+1\"], [\"a\", \"é\"], [\"b\", \"\"]]
Url.parse_query(Url.build_query(pairs)) == pairs"
    ));
}

#[test]
fn uuids_are_read_in_their_usual_forms() {
    let plain = "f81d4fae-7dec-11d0-a765-00a0c91e6bf6";
    for form in [
        plain.to_string(),
        plain.to_uppercase(),
        format!("{{{plain}}}"),
        format!("urn:uuid:{plain}"),
        plain.replace('-', ""),
    ] {
        assert_eq!(
            string(&format!("Uuid.parse(\"{form}\") ?? \"none\"")),
            plain
        );
    }
    for wrong in [
        "",
        "{f81d4fae-7dec-11d0-a765-00a0c91e6bf6",
        "f81d4fae-7dec-11d0-a765-00a0c91e6bf",
        "f81d4fae7-dec-11d0-a765-00a0c91e6bf6",
        "g81d4fae-7dec-11d0-a765-00a0c91e6bf6",
    ] {
        assert!(boolean(&format!(
            "Uuid.is_valid(\"{wrong}\") == false && Uuid.version(\"{wrong}\") == none"
        )));
    }
}
