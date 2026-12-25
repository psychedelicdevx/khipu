use super::joined;
use crate::testing::{error, string};

const BASE: &str = "http://a/b/c/d;p?q";

#[test]
fn the_examples_of_rfc_3986_hold() {
    for (link, whole) in [
        ("g:h", "g:h"),
        ("g", "http://a/b/c/g"),
        ("./g", "http://a/b/c/g"),
        ("g/", "http://a/b/c/g/"),
        ("/g", "http://a/g"),
        ("//g", "http://g"),
        ("?y", "http://a/b/c/d;p?y"),
        ("g?y", "http://a/b/c/g?y"),
        ("#s", "http://a/b/c/d;p?q#s"),
        ("g#s", "http://a/b/c/g#s"),
        ("g?y#s", "http://a/b/c/g?y#s"),
        (";x", "http://a/b/c/;x"),
        ("g;x", "http://a/b/c/g;x"),
        ("g;x?y#s", "http://a/b/c/g;x?y#s"),
        ("", "http://a/b/c/d;p?q"),
        (".", "http://a/b/c/"),
        ("./", "http://a/b/c/"),
        ("..", "http://a/b/"),
        ("../", "http://a/b/"),
        ("../g", "http://a/b/g"),
        ("../..", "http://a/"),
        ("../../", "http://a/"),
        ("../../g", "http://a/g"),
        ("../../../g", "http://a/g"),
        ("../../../../g", "http://a/g"),
        ("/./g", "http://a/g"),
        ("/../g", "http://a/g"),
        ("g.", "http://a/b/c/g."),
        (".g", "http://a/b/c/.g"),
        ("g..", "http://a/b/c/g.."),
        ("..g", "http://a/b/c/..g"),
        ("./../g", "http://a/b/g"),
        ("./g/.", "http://a/b/c/g/"),
        ("g/./h", "http://a/b/c/g/h"),
        ("g/../h", "http://a/b/c/h"),
        ("g;x=1/./y", "http://a/b/c/g;x=1/y"),
        ("g;x=1/../y", "http://a/b/c/y"),
        ("g?y/./x", "http://a/b/c/g?y/./x"),
        ("g?y/../x", "http://a/b/c/g?y/../x"),
        ("g#s/./x", "http://a/b/c/g#s/./x"),
        ("g#s/../x", "http://a/b/c/g#s/../x"),
        ("http:g", "http:g"),
    ] {
        assert_eq!(joined(BASE, link).as_deref(), Ok(whole), "{link}");
    }
}

#[test]
fn a_link_is_read_from_bases_without_a_path_or_a_host() {
    for (base, link, whole) in [
        ("http://a", "g", "http://a/g"),
        ("http://a?q", "../g", "http://a/g"),
        ("mailto:x", "y", "mailto:y"),
        ("x:/a/b", "..//c", "x:/.//c"),
        ("http://a/b#s", "", "http://a/b"),
        ("http://a/ä/b", "ö?ü", "http://a/ä/ö?ü"),
    ] {
        assert_eq!(joined(base, link).as_deref(), Ok(whole), "{base} {link}");
    }
}

#[test]
fn a_base_needs_a_scheme() {
    assert_eq!(string("Url.join(\"https://a/b\", \" c \")"), "https://a/c");
    let found = error("1\nUrl.join(\"/b\", \"c\")");
    assert_eq!(
        (found.message.as_str(), found.line),
        (
            "Url.join needs a base with a scheme such as https://, got '/b'",
            2
        )
    );
}
