use crate::testing::{error, string};

#[test]
fn a_way_that_cannot_be_told_from_the_text_is_an_error() {
    let mixed = error("let a = \"/data\"\nPath.relative_to(a, \"logs\")");
    assert_eq!(
        (mixed.line, mixed.message.as_str()),
        (
            2,
            "relative_to requires Path.is_absolute(path) == Path.is_absolute(folder) (path = \"/data\", folder = \"logs\")"
        )
    );
    let above = error("Path.relative_to(\"data\", \"../logs\")");
    assert_eq!(
        (above.line, above.message.as_str()),
        (
            1,
            "cannot tell the way to data from ../logs, which starts above the folder both are in"
        )
    );
    assert_eq!(crate::codes::code(&above.message, "runtime"), Some("K402"));
}

#[test]
fn paths_are_taken_apart_and_put_together() {
    let all = |call: &str| {
        string(&format!(
            "[\"\", \"/\", \"a\", \"a/\", \"/a\", \"a/b.c\", \"..\", \"../b\", \"a.\", \".a.b\"].map(fn(path: string) -> string {{ return {call} }}).join(\"|\")"
        ))
    };
    assert_eq!(all("Path.name(path)"), "||a|a|a|b.c|..|b|a.|.a.b");
    assert_eq!(all("Path.parent(path)"), ".|/|.|.|/|a|.|..|.|.");
    assert_eq!(all("Path.extension(path)"), "|||||c||||b");
    assert_eq!(all("Path.stem(path)"), "||a|a|a|b|..|b|a.|.a");
    assert_eq!(
        all("Path.normalize(path)"),
        ".|/|a|a|/a|a/b.c|..|../b|a.|.a.b"
    );
}
