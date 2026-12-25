use super::*;

fn check(cases: &[(&str, &str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(pattern, text, expected)| {
            let got = found(&made(pattern), text);
            (got != *expected).then(|| format!("{pattern:?} on {text:?}: {expected} but {got}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn literals() {
    check(&[
        ("", "", "0:0"),
        ("", "abc", "0:0"),
        ("a", "a", "0:1"),
        ("a", "", "none"),
        ("a", "b", "none"),
        ("a", "ba", "1:2"),
        ("abc", "xabcy", "1:4"),
        ("abc", "ababc", "2:5"),
        ("aab", "aaab", "1:4"),
        ("abcabd", "abcabcabd", "3:9"),
        ("ABC", "abc", "none"),
        ("é", "café", "3:4"),
        ("fé", "café fé", "2:4"),
        ("日本", "ニ日本", "1:3"),
        ("😀", "a😀b", "1:2"),
        ("a b", "a b", "0:3"),
        ("]", "a]", "1:2"),
        ("}", "a}", "1:2"),
        ("{", "a{", "1:2"),
        ("a{", "a{", "0:2"),
        ("a{x}", "a{x}", "0:4"),
        ("a{1", "a{1", "0:3"),
        ("a{1,", "a{1,", "0:4"),
        ("a{,}", "a{,}", "0:4"),
        ("{}", "{}", "0:2"),
        ("a-b", "a-b", "0:3"),
        ("a,b", "a,b", "0:3"),
        ("#", "a#", "1:2"),
        ("&&", "a&&b", "1:3"),
    ]);
}

#[test]
fn texts_a_pattern_starts_with() {
    let first = |pattern: &str| made(pattern).first;
    for (pattern, expected) in [
        ("abc", "abc"),
        ("a(bc)d", "abcd"),
        ("abc*", "ab"),
        ("ab+c", "ab"),
        ("(ab){2}c", "ab"),
        ("(ab*){2}c", "a"),
        ("ab?", "a"),
        ("a|b", ""),
        ("abc|abd", "ab"),
        ("\\bab\\b", "ab"),
        ("^a", "a"),
        ("a$", "a"),
        ("(?i)a", ""),
        ("(?i)5a", "5"),
        ("é.", "é"),
        ("", ""),
        (".a", ""),
    ] {
        assert_eq!(first(pattern), expected, "{pattern}");
    }
    for (pattern, expected) in [
        ("[rs]k_live_[0-9]{20}", "k_live_"),
        ("ab?cd", "cd"),
        ("a(bc)+d", "bc"),
        ("\\w+(@)x|y", ""),
        ("(ab|abc)d", "d"),
        ("a.bc\\b1", "bc1"),
    ] {
        assert_eq!(made(pattern).needed, expected, "{pattern}");
    }
    check(&[
        ("ab+c", "abb abbc", "4:8"),
        ("(ab)+c", "ab abababc", "3:10 7:9"),
        ("(ab)+c", "ababab ababc", "7:12 9:11"),
        ("\\bab", "xab bab ab", "8:10"),
        ("[rs]k_1", "k_1 sk_1", "4:8"),
        ("é+a", "éb ééa", "3:6"),
    ]);
}

#[test]
fn escapes() {
    check(&[
        (r"\.", "a.b", "1:2"),
        (r"\.", "ab", "none"),
        (r"\*\+\?", "a*+?", "1:4"),
        (r"\(\)", "()", "0:2"),
        (r"\[\]", "[]", "0:2"),
        (r"\{\}", "{}", "0:2"),
        (r"\|", "a|b", "1:2"),
        (r"\\", r"a\b", "1:2"),
        (r"\^\$", "^$", "0:2"),
        (r"\/", "a/b", "1:2"),
        (r"\-", "a-b", "1:2"),
        (r"\ ", "a b", "1:2"),
        (r"\#", "a#b", "1:2"),
        (r"\é", "é", "0:1"),
        (r"\n", "a\nb", "1:2"),
        (r"\r\n", "a\r\nb", "1:3"),
        (r"\t", "a\tb", "1:2"),
        (r"\f\v", "\x0c\x0b", "0:2"),
        (r"\0", "a\0", "1:2"),
        (r"\x41", "xA", "1:2"),
        (r"\x4a\x4B", "JK", "0:2"),
        (r"\x{e9}", "é", "0:1"),
        (r"\u00e9", "é", "0:1"),
        (r"\u{1f600}", "a😀", "1:2"),
        (r"\u00411", "A1", "0:2"),
        (r"[\x41-\x43]+", "xABCD", "1:4"),
        (r"[\u{3b1}-\u{3c9}]+", "abγδ", "2:4"),
        (r"[\b]", "a\x08", "1:2"),
        (r"[\n]", "a\n", "1:2"),
        (r"[\]]", "a]", "1:2"),
        (r"[\\]", r"a\", "1:2"),
        (r"[\-a]+", "b-a-", "1:4"),
        (r"[\^a]+", "b^a", "1:3"),
    ]);
}

#[test]
fn classes() {
    check(&[
        ("[abc]", "xb", "1:2"),
        ("[abc]", "xyz", "none"),
        ("[a-c]+", "xabcd", "1:4"),
        ("[a-cx-z]+", "mabxyzn", "1:6"),
        ("[a-a]", "a", "0:1"),
        ("[^abc]", "abcd", "3:4"),
        ("[^abc]", "abc", "none"),
        ("[^a]", "a\n", "1:2"),
        ("[^a-z]+", "abCDe", "2:4"),
        ("[]a]+", "x]a]", "1:4"),
        ("[^]a]+", "]xya", "1:3"),
        ("[a-]+", "xa-a", "1:4"),
        ("[-a]+", "xa-a", "1:4"),
        ("[a^]+", "x^a", "1:3"),
        ("[.]", "a.", "1:2"),
        ("[*+?]+", "a*+?b", "1:4"),
        ("[(|)]+", "a(|)b", "1:4"),
        ("[$]", "a$", "1:2"),
        ("[[]", "a[", "1:2"),
        ("[a[b]+", "xa[b", "1:4"),
        ("[:a]+", "x:a", "1:3"),
        ("[é-ë]+", "eèéêëì", "2:5"),
        ("[^é]", "éa", "1:2"),
        ("[日本]+", "a本日b", "1:3"),
        ("[😀-😂]", "x😁", "1:2"),
        ("[a-z0-9_]+", "--ab_9--", "2:6"),
        ("[a-z&&b]+", "x&b", "0:3"),
    ]);
}

#[test]
fn shorthands() {
    check(&[
        (r"\d+", "ab123c", "2:5"),
        (r"\d", "abc", "none"),
        (r"\d", "٣", "none"),
        (r"\D+", "12ab3", "2:4"),
        (r"\D", "٣", "0:1"),
        (r"\w+", "--ab_1é--", "2:7"),
        (r"\w+", "Привет, мир", "0:6"),
        (r"\w+", "日本語。", "0:3"),
        (r"\w+", "٣x", "0:2"),
        (r"\W+", "ab, cd", "2:4"),
        (r"\W", "é", "none"),
        (r"\s+", "a \t\r\n\x0b\x0cb", "1:7"),
        (r"\s", "a\u{a0}", "1:2"),
        (r"\s", "a\u{2003}", "1:2"),
        (r"\S+", "  ab  ", "2:4"),
        (r"\S", " \n", "none"),
        (r"[\d]+", "a12", "1:3"),
        (r"[\d.]+", "v1.2.3b", "1:6"),
        (r"[^\d]+", "12ab3", "2:4"),
        (r"[\w-]+", "+a-b+", "1:4"),
        (r"[^\w\s]+", "ab !? c", "3:5"),
        (r"[\D]+", "1a2", "1:2"),
        (r"[\s\S]+", "a\nb", "0:3"),
        (r"[^\s\S]", "a\nb", "none"),
        (r"[\W\d]+", "ab-1c", "2:4"),
    ]);
}

#[test]
fn dots() {
    check(&[
        (".", "a", "0:1"),
        (".", "", "none"),
        (".", "\n", "none"),
        (".", "\na", "1:2"),
        (".", "\r", "0:1"),
        (".", "é", "0:1"),
        (".", "😀", "0:1"),
        ("a.c", "abc", "0:3"),
        ("a.c", "a\nc", "none"),
        ("a.c", "aéc", "0:3"),
        (".*", "ab\ncd", "0:2"),
        (".+c", "abcabc", "0:6"),
        ("(?s).", "\n", "0:1"),
        ("(?s).*", "ab\ncd", "0:5"),
        ("(?s:a.)b", "a\nb", "0:3"),
        ("(?s:.)(.)", "\na", "0:2 1:2"),
        ("(?s:.).", "\n\n", "none"),
    ]);
}

#[test]
fn places() {
    check(&[
        ("^a", "ab", "0:1"),
        ("^b", "ab", "none"),
        ("^", "abc", "0:0"),
        ("$", "abc", "3:3"),
        ("^$", "", "0:0"),
        ("^$", "a", "none"),
        ("b$", "ab", "1:2"),
        ("a$", "ab", "none"),
        ("a$", "a\n", "none"),
        ("a^b", "ab", "none"),
        ("a$b", "ab", "none"),
        ("^a", "b\na", "none"),
        ("^^a$$", "a", "0:1"),
        ("(^a)", "a", "0:1 0:1"),
        ("(^|b)a", "ba", "0:2 0:1"),
        ("(^|b)a", "a", "0:1 0:0"),
        ("(^|b)a", "ca", "none"),
        ("a(b|$)", "ca", "1:2 2:2"),
        ("(?m)^a", "b\na", "2:3"),
        ("(?m)a$", "a\nb", "0:1"),
        ("(?m)^$", "a\n\nb", "2:2"),
        ("(?m)^", "a\n", "0:0"),
        ("(?m)$", "ab\n", "2:2"),
        ("(?m)^b", "a\r\nb", "3:4"),
        ("(?m)a$", "a\r\n", "none"),
        ("(?m)^ab$", "x\nab\ny", "2:4"),
        ("(?m:^)b$", "a\nb", "2:3"),
        ("(?m:^)b$", "a\nb\n", "none"),
        (r"\Aa", "a", "0:1"),
        (r"(?m)\Aa", "b\na", "none"),
        (r"a\z", "ba", "1:2"),
        (r"(?m)a\z", "a\na", "2:3"),
        (r"a\z", "a\n", "none"),
        ("x*$", "axx", "1:3"),
        ("x*$", "axxb", "4:4"),
    ]);
}

#[test]
fn edges_of_words() {
    check(&[
        (r"\bcat\b", "a cat!", "2:5"),
        (r"\bcat\b", "concat", "none"),
        (r"\bcat\b", "cats", "none"),
        (r"\bcat\b", "cat", "0:3"),
        (r"\b", "", "none"),
        (r"\b", "  ", "none"),
        (r"\b", " a", "1:1"),
        (r"\B", "", "0:0"),
        (r"\B", "a", "none"),
        (r"\B", "ab", "1:1"),
        (r"\Bcat", "concat", "3:6"),
        (r"\Bcat", "cat", "none"),
        (r"cat\B", "cats", "0:3"),
        (r"\w+\b", "ab cd", "0:2"),
        (r"\b\w", "- é", "2:3"),
        (r"\bt", "été", "none"),
        (r"\b\d+\b", "a1 22 b3", "3:5"),
        (r"a\b.", "a-", "0:2"),
        (r"a\b.", "ab", "none"),
        (r"a\b\n", "a\n", "0:2"),
        (r"(\b|x)a", "xa", "0:2 0:1"),
        (r"\b\B", "a b", "none"),
        (r"\b_", "a _", "2:3"),
    ]);
}

#[test]
fn repeats() {
    check(&[
        ("a*", "aaa", "0:3"),
        ("a*", "baa", "0:0"),
        ("a+", "baa", "1:3"),
        ("a+", "b", "none"),
        ("a?", "aa", "0:1"),
        ("a?", "b", "0:0"),
        ("ab*", "a", "0:1"),
        ("ab*c", "abbbc", "0:5"),
        ("ab+c", "ac", "none"),
        ("ab?c", "ac", "0:2"),
        ("ab?c", "abc", "0:3"),
        ("ab?c", "abbc", "none"),
        ("a{3}", "aaaa", "0:3"),
        ("a{3}", "aa", "none"),
        ("a{2,3}", "aaaa", "0:3"),
        ("a{2,3}", "a", "none"),
        ("a{2,}", "aaaa", "0:4"),
        ("a{2,}", "a", "none"),
        ("a{0,2}", "aaa", "0:2"),
        ("a{,2}", "aaa", "0:2"),
        ("a{0}", "a", "0:0"),
        ("a{0}b", "ab", "1:2"),
        ("a{0,0}", "a", "0:0"),
        ("a{1}", "aa", "0:1"),
        ("a{0,}", "aa", "0:2"),
        ("a{1,1}", "aa", "0:1"),
        ("(?:ab){2}", "ababab", "0:4"),
        ("(ab){2}", "ababab", "0:4 2:4"),
        ("[ab]{2,}c", "ababc", "0:5"),
        ("é+", "aééb", "1:3"),
        ("é{2}", "ééé", "0:2"),
        ("a*a", "aaa", "0:3"),
        ("a*ab", "aaab", "0:4"),
        (".*b", "abab", "0:4"),
        (".*.*c", "abc", "0:3"),
        ("a+a+", "aaa", "0:3"),
        ("a+a+", "a", "none"),
        ("x{2}{", "xx{", "0:3"),
        ("(a{2}){2}", "aaaaa", "0:4 2:4"),
        ("(a?){3}", "aa", "0:2 2:2"),
        ("(a|b){2,3}", "abab", "0:3 2:3"),
    ]);
}

#[test]
fn lazy_repeats() {
    check(&[
        ("a*?", "aaa", "0:0"),
        ("a+?", "aaa", "0:1"),
        ("a??", "a", "0:0"),
        ("a??b", "ab", "0:2"),
        ("a*?b", "aab", "0:3"),
        ("a{2,4}?", "aaaa", "0:2"),
        ("a{2,}?", "aaaa", "0:2"),
        ("a{2}?", "aaaa", "0:2"),
        ("a{,3}?b", "aab", "0:3"),
        ("<.*?>", "<a><b>", "0:3"),
        ("<.*>", "<a><b>", "0:6"),
        ("<.+?>", "<><b>", "0:5"),
        ("(.*?),(.*)", "a,b,c", "0:5 0:1 2:5"),
        ("(.*),(.*)", "a,b,c", "0:5 0:3 4:5"),
        ("(a+?)(a*)", "aaa", "0:3 0:1 1:3"),
        ("(a+)(a*?)", "aaa", "0:3 0:3 3:3"),
        ("(a*?)$", "aaa", "0:3 0:3"),
        ("(a*?)(a*)", "aa", "0:2 0:0 0:2"),
        ("(?:ab)+?", "abab", "0:2"),
        ("(a??)(a)", "aa", "0:1 0:0 0:1"),
        ("(a?)(a)", "aa", "0:2 0:1 1:2"),
        ("\".*?\"", "say \"a\" \"b\"", "4:7"),
    ]);
}

#[test]
fn either_side() {
    check(&[
        ("a|b", "b", "0:1"),
        ("a|b", "ba", "0:1"),
        ("a|b", "c", "none"),
        ("a|ab", "ab", "0:1"),
        ("ab|a", "ab", "0:2"),
        ("a|ab|abc", "abc", "0:1"),
        ("abc|ab|a", "abc", "0:3"),
        ("(a|ab)(c|bcd)", "abcd", "0:4 0:1 1:4"),
        ("(ab|a)(c|bcd)", "abcd", "0:3 0:2 2:3"),
        ("(a|ab)(c|bcd)(d*)", "abcd", "0:4 0:1 1:4 4:4"),
        ("cat|dog", "hotdog", "3:6"),
        ("b|abc", "abc", "0:3"),
        ("bc|abd|c", "abc", "1:3"),
        ("a|", "a", "0:1"),
        ("a|", "b", "0:0"),
        ("|a", "a", "0:0"),
        ("|", "a", "0:0"),
        ("(|a)b", "ab", "0:2 0:1"),
        ("(?:|a)(b)", "b", "0:1 0:1"),
        ("(a|b)*", "abab", "0:4 3:4"),
        ("(a|b|c|d)+e", "xabcde", "1:6 4:5"),
        ("^a|b$", "cb", "1:2"),
        ("^(a|b)$", "ab", "none"),
        ("^a|b$", "ab", "0:1"),
        ("(foo|foobar)$", "foobar", "0:6 0:6"),
        ("(foo|foobar)", "foobar", "0:3 0:3"),
        ("x(~~)*(~~F)?", "x~~~~F", "0:5 3:5 -"),
    ]);
}

#[test]
fn groups() {
    check(&[
        ("(a)", "a", "0:1 0:1"),
        ("(a)(b)", "ab", "0:2 0:1 1:2"),
        ("((a)(b))", "ab", "0:2 0:2 0:1 1:2"),
        ("(a)|(b)", "b", "0:1 - 0:1"),
        ("(a)?b", "b", "0:1 -"),
        ("(a)?b", "ab", "0:2 0:1"),
        ("(a*)b", "b", "0:1 0:0"),
        ("(a)*", "aaa", "0:3 2:3"),
        ("(a)*", "b", "0:0 -"),
        ("(a*)*", "aa", "0:2 2:2"),
        ("(a*)*", "b", "0:0 0:0"),
        ("(a*)+", "b", "0:0 0:0"),
        ("(a*)+", "aa", "0:2 2:2"),
        ("(a|b*)*", "abb", "0:3 3:3"),
        ("(|a)*", "aa", "0:0 0:0"),
        ("(|a)+", "aa", "0:0 0:0"),
        ("(a|)+", "aa", "0:2 2:2"),
        ("(b|a*?)+", "baaAAb", "0:1 1:1"),
        ("(?:(a|b*?)*c)*", "abcb", "0:3 2:2"),
        ("(((a*)*)*)*", "aa", "0:2 2:2 2:2 2:2"),
        ("(?:\\b|a)+", "aa", "0:0"),
        ("(?:(a)|b)*", "ab", "0:2 0:1"),
        ("(?:(a)|(b))*", "ab", "0:2 0:1 1:2"),
        ("(?:a)", "a", "0:1"),
        ("(?:a)(b)", "ab", "0:2 1:2"),
        ("()", "a", "0:0 0:0"),
        ("()()", "", "0:0 0:0 0:0"),
        ("(())", "", "0:0 0:0 0:0"),
        ("(?<x>a)", "ba", "1:2 1:2"),
        ("(?P<x>a)(?<y_1>b)", "ab", "0:2 0:1 1:2"),
        ("(é)(.)", "aéb", "1:3 1:2 2:3"),
        ("(a(b(c(d))))", "abcd", "0:4 0:4 1:4 2:4 3:4"),
        ("(a+)(b+)?(c+)", "aacc", "0:4 0:2 - 2:4"),
        ("(a+|b)(c)?", "aab", "0:2 0:2 -"),
        ("((a)|b){2}", "ab", "0:2 1:2 0:1"),
        ("(a){0}b", "ab", "1:2 -"),
    ]);
}

#[test]
fn flags() {
    check(&[
        ("(?i)abc", "xABc", "1:4"),
        ("(?i)[a-c]+", "xABc", "1:4"),
        ("(?i)[^a]", "Ab", "1:2"),
        ("(?i)[^a]", "aA", "none"),
        ("(?i)É", "é", "0:1"),
        ("(?i)straße", "STRAẞE", "0:6"),
        ("(?i)straße", "STRASSE", "none"),
        ("(?i)σ", "ς", "0:1"),
        ("(?i)k", "\u{212a}", "0:1"),
        ("(?i)[k]", "\u{212a}", "0:1"),
        ("(?i)привет", "ПРИВЕТ", "0:6"),
        ("(?i)i", "İ", "none"),
        (r"(?i)\x41", "a", "0:1"),
        (r"(?i)\w+", "aB", "0:2"),
        ("a(?i)b", "aB", "0:2"),
        ("a(?i)b", "AB", "none"),
        ("a(?i:b)c", "aBc", "0:3"),
        ("a(?i:b)c", "aBC", "none"),
        ("(?:a(?i)b)c", "aBc", "0:3"),
        ("(?:a(?i)b)c", "aBC", "none"),
        ("(?i)a(?-i)b", "Ab", "0:2"),
        ("(?i)a(?-i)b", "AB", "none"),
        ("(?i:a|b)c", "Bc", "0:2"),
        ("(?i)a|b", "B", "0:1"),
        ("(a(?i)b|c)", "C", "0:1 0:1"),
        ("(?is)a.b", "A\nB", "0:3"),
        ("(?i-s)a.b", "A\nB", "none"),
        ("(?im)^b", "a\nB", "2:3"),
        ("(?x) a b c ", "abc", "0:3"),
        ("(?x) a \\  b", "a b", "0:3"),
        ("(?x) a [ ] b", "a b", "0:3"),
        ("(?x) a # the letter\n b", "ab", "0:2"),
        ("(?x) a # the end", "a", "0:1"),
        ("(?x) a + b", "aab", "0:3"),
        ("(?x) a {2} b", "aab", "0:3"),
        ("(?x) \\# [#] ", "##", "0:2"),
        ("(?x: a ) b", "a b", "0:3"),
        ("(?x)(?-x) a", " a", "0:2"),
        ("(?x) ( a | b ) ", "b", "0:1 0:1"),
        ("(?i)", "", "0:0"),
    ]);
}

#[test]
fn patterns_people_write() {
    check(&[
        (
            r"(\d{4})-(\d\d)-(\d\d)",
            "on 2026-12-24.",
            "3:13 3:7 8:10 11:13",
        ),
        (r"^[\w.+-]+@[\w-]+\.[\w.-]+$", "ada@example.com", "0:15"),
        (r"^[\w.+-]+@[\w-]+\.[\w.-]+$", "ada@example", "none"),
        (r"^#?([0-9a-f]{6}|[0-9a-f]{3})$", "#ff8800", "0:7 1:7"),
        (r"^#?([0-9a-f]{6}|[0-9a-f]{3})$", "#ff88", "none"),
        (
            r"(?m)^(\w+)\s*=\s*(.*?)\s*$",
            "# x\nname = Ada  \n",
            "4:17 4:8 11:14",
        ),
        (
            r"(https?)://([^/\s]+)(/\S*)?",
            "see http://a.b/c?d now",
            "4:18 4:8 11:14 14:18",
        ),
        (
            r"(https?)://([^/\s]+)(/\S*)?",
            "see https://a.b now",
            "4:15 4:9 12:15 -",
        ),
        (r"-?\d+(\.\d+)?([eE][+-]?\d+)?", "x=-1.5e3;", "2:8 4:6 6:8"),
        (r"-?\d+(\.\d+)?([eE][+-]?\d+)?", "x=7", "2:3 - -"),
        (r"^\s+|\s+$", "  a  ", "0:2"),
        (r#""(\\.|[^"\\])*""#, r#"a "b\"c" d"#, "2:8 6:7"),
        (
            r"^(\+\d{1,3} )?\d{2,3}( \d{3}){2}$",
            "+383 44 123 456",
            "0:15 0:5 11:15",
        ),
        (r"\b(\w+)\.(\w+)\(", "x = list.push(1)", "4:14 4:8 9:13"),
        (r"^(25[0-5]|2[0-4]\d|1?\d?\d)$", "249", "0:3 0:3"),
        (r"^(25[0-5]|2[0-4]\d|1?\d?\d)$", "256", "none"),
        (r"(?i)<br\s*/?>", "a<BR />b", "1:7"),
        (
            r"/users/(\d+)/posts/([a-z-]+)$",
            "/users/7/posts/a-b",
            "0:18 7:8 15:18",
        ),
        (r"\$(\d+)(?:\.(\d\d))?", "cost $12.50", "5:11 6:8 9:11"),
        (r"^(?:(\d+):)?(\d+):(\d+)$", "59:30", "0:5 - 0:2 3:5"),
    ]);
}

#[test]
fn a_wrong_pattern_says_where_and_why() {
    let cases = [
        (
            "a(b",
            "2, '(b': this '(' is never closed, write \\( for the character",
        ),
        (
            "a)b",
            "2, ')b': this ')' closes no group, write \\) for the character",
        ),
        (
            "[a",
            "1, '[a': this '[' is never closed, write \\[ for the character",
        ),
        (
            "[]",
            "1, '[]': this '[' is never closed, write \\[ for the character",
        ),
        (
            "[a-",
            "1, '[a-': this '[' is never closed, write \\[ for the character",
        ),
        (
            "*a",
            "1, '*a': there is nothing to repeat before this '*', write \\* for the character",
        ),
        (
            "a|+",
            "3, '+': there is nothing to repeat before this '+', write \\+ for the character",
        ),
        (
            "(?:?)",
            "4, '?)': there is nothing to repeat before this '?', write \\? for the character",
        ),
        (
            "a**",
            "3, '*': this repeats a repeat, put the first one in a group: (?:...)",
        ),
        (
            "a{2}{3}",
            "5, '{3}': this repeats a repeat, put the first one in a group: (?:...)",
        ),
        (
            "a*+",
            "3, '+': a repeat that never gives back, such as a*+, is not supported",
        ),
        (
            "^*",
            "2, '*': a place in the text such as ^ or \\b cannot be repeated",
        ),
        (
            "a{3,2}",
            "2, '{3,2}': the least count 3 is more than the most, 2",
        ),
        ("[z-a]", "2, 'z-a]': the range z-a runs backwards"),
        (
            "[a-\\d]",
            "2, 'a-\\d]': a range goes from one character to another, write \\- for the character",
        ),
        (
            "[[:alpha:]]",
            "2, '[:alpha:]]': names such as [:alpha:] are not supported, write a-zA-Z",
        ),
        ("é\\y", "2, '\\y': unknown escape '\\y'"),
        (
            "a\\",
            "2, '\\': a \\ needs a character after it, write \\\\ for the character",
        ),
        (
            "[\\",
            "2, '\\': a \\ needs a character after it, write \\\\ for the character",
        ),
        (
            "\\p{L}",
            "1, '\\p{L}': \\p is not supported, write \\w for letters and digits or a range such as [α-ω]",
        ),
        (
            "\\x4",
            "1, '\\x4': a character by its number is written \\x41, \\u0041 or \\u{1f600}",
        ),
        (
            "\\u{d800}",
            "1, '\\u{d800}': a character by its number is written \\x41, \\u0041 or \\u{1f600}",
        ),
        (
            "\\u{41",
            "1, '\\u{41': a character by its number is written \\x41, \\u0041 or \\u{1f600}",
        ),
        (
            "a\\Z",
            "2, '\\Z': \\Z is not supported, write \\z for the end of the text",
        ),
        (
            "(a)\\1",
            "4, '\\1': a group cannot be matched again later in the pattern, since that can take time that grows without bound",
        ),
        (
            "a(?=b)",
            "2, '(?=b)': looking ahead with (?=...) is not supported, since it can take time that grows without bound",
        ),
        (
            "a(?!b)",
            "2, '(?!b)': looking ahead with (?!...) is not supported, since it can take time that grows without bound",
        ),
        (
            "(?<=a)b",
            "1, '(?<=a)b': looking behind with (?<=...) is not supported, since it can take time that grows without bound",
        ),
        (
            "(?<!a)b",
            "1, '(?<!a)b': looking behind with (?<!...) is not supported, since it can take time that grows without bound",
        ),
        (
            "(?>a)",
            "1, '(?>a)': a group that never gives back, (?>...), is not supported",
        ),
        (
            "(?q)",
            "1, '(?q)': after '(?' comes one of the flags i, m, s and x, a ':' or a name as in (?<year>...)",
        ),
        (
            "(?)",
            "1, '(?)': after '(?' comes one of the flags i, m, s and x, a ':' or a name as in (?<year>...)",
        ),
        (
            "(?<1a>b)",
            "4, '1a>b)': a group's name is made of a-z, A-Z, 0-9 and _, does not start with a digit and ends with '>'",
        ),
        ("(?<a>b)(?<a>c)", "11, 'a>c)': two groups are named 'a'"),
        (
            "abcdefghij(klmnopqrstuvwxyz012345",
            "11, '(klmnopqrstuvwxyz012...': this '(' is never closed, write \\( for the character",
        ),
    ];
    for (pattern, expected) in cases {
        assert_eq!(
            Regex::new(pattern).unwrap_err(),
            format!("wrong pattern at character {expected}"),
            "{pattern}"
        );
    }
}

#[test]
fn a_pattern_can_only_be_so_large() {
    let large = "wrong pattern: it is too large once its counted repeats are written out";
    for pattern in [
        "a{10001}",
        "((a{100}){100}){100}",
        "((){4000000000}){4000000000}",
        "(a?){3,4000000000}",
        "\\w{99999999999999999999}",
    ] {
        assert_eq!(Regex::new(pattern).unwrap_err(), large, "{pattern}");
    }
    assert_eq!(Regex::new(&"(a)".repeat(3000)).unwrap_err(), large);
    let deep = format!("{}a{}", "(".repeat(300), ")".repeat(300));
    let error = Regex::new(&deep).unwrap_err();
    assert!(
        error.ends_with("groups are nested more than 200 deep"),
        "{error}"
    );
    made("[a-z]{2,63}(\\.[a-z]{2,63}){3}");
    made("a{9000}");
}
