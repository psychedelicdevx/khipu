use crate::testing::{error, run};

fn shown(source: &str) -> String {
    run(source).unwrap().unwrap().to_string()
}

#[test]
fn take_and_drop_stop_at_the_end() {
    assert_eq!(shown("[1, 2, 3].take(9)"), "[1, 2, 3]");
    assert_eq!(shown("[1, 2, 3].drop(9)"), "[]");
    assert_eq!(shown("[1, 2, 3].take(0)"), "[]");
    let wrong = error("let xs = [1, 2]\nxs.take(-1)");
    assert_eq!(
        (wrong.line, wrong.message.as_str()),
        (2, "take needs a whole number of 0 or more, got -1")
    );
    assert_eq!(
        error("[1].drop(0.5)").message,
        "drop needs a whole number, got 0.5"
    );
}

#[test]
fn chunks_and_windows_at_the_edges() {
    assert_eq!(shown("[1, 2, 3, 4].chunks(2)"), "[[1, 2], [3, 4]]");
    assert_eq!(shown("[1, 2].chunks(5)"), "[[1, 2]]");
    assert_eq!(shown("[].chunks(5)"), "[]");
    assert_eq!(shown("[1, 2].windows(2)"), "[[1, 2]]");
    assert_eq!(shown("[1, 2].windows(5)"), "[]");
    assert_eq!(
        error("[1].chunks(0)").message,
        "chunks needs a whole number of 1 or more, got 0"
    );
    assert_eq!(
        error("[1].windows(0)").message,
        "windows needs a whole number of 1 or more, got 0"
    );
}

#[test]
fn flat_opens_one_level_and_keeps_the_type() {
    assert_eq!(shown("[[[1], [2]], [[3]]].flat()"), "[[1], [2], [3]]");
    assert_eq!(
        shown("let n: list<number> = [[1], [2]].flat()\nn"),
        "[1, 2]"
    );
    assert_eq!(
        error("let n: list<string> = [[1], [2]].flat()").message,
        "'n' should be list<string>, got list<number>"
    );
}

#[test]
fn zip_stops_at_the_shorter_list() {
    assert_eq!(shown("[1, 2, 3].zip([true])"), "[[1, true]]");
    assert_eq!(shown("[].zip([1])"), "[]");
    let wrong = error("[\"a\"].zip_with([1], fn(a: number, b: number) -> number { return b })");
    let start = "argument 2 of 'list.zip_with' should be fn(string, ";
    assert!(wrong.message.starts_with(start), "{}", wrong.message);
}

#[test]
fn last_index_of_compares_as_index_of_does() {
    let mixed = "let xs: list<any> = [1, \"a\", { x: 1 }, \"a\", none]\n";
    assert_eq!(shown(&format!("{mixed}xs.last_index_of(\"a\")")), "3");
    assert_eq!(shown(&format!("{mixed}xs.last_index_of({{ x: 1 }})")), "2");
    assert_eq!(shown(&format!("{mixed}xs.last_index_of(true)")), "none");
}

#[test]
fn an_empty_list_has_no_average() {
    let empty = "let empty: list<number> = []\n";
    assert_eq!(shown(&format!("{empty}empty.average()")), "none");
    assert_eq!(shown(&format!("{empty}empty.median()")), "none");
    assert_eq!(shown(&format!("{empty}empty.product()")), "1");
    assert_eq!(
        error("[\"a\"].average()").message,
        "list.average needs a list<number>, got list<string>"
    );
}
