use super::{base64, base64_decode, percent_decode};
use crate::testing::{boolean, error};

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
