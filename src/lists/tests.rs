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

#[test]
fn lists_are_sorted_by_their_first_difference() {
    assert_eq!(
        shown("[[2, \"a\"], [1, \"b\"], [1], [1, \"a\"]].sorted()"),
        "[[1], [1, \"a\"], [1, \"b\"], [2, \"a\"]]"
    );
    let mixed = "can only sort numbers or strings, got number and string";
    assert_eq!(
        error("let xs: list<any> = [[1, 2], [2, \"a\"]]\nxs.sorted()").message,
        mixed
    );
    assert_eq!(
        error("let xs: list<any> = [[1], [1, 2], [2, \"a\"]]\nxs.sorted()").message,
        mixed
    );
    assert_eq!(
        error("let xs: list<any> = [[1], 2]\nxs.sorted()").message,
        "can only sort numbers or strings, got list and number"
    );
    assert_eq!(
        error("let xs: list<any> = [2, [1]]\nxs.sorted()").message,
        "can only sort numbers or strings, got number and list"
    );
    assert_eq!(
        error("[[[1]], [[2]]].sorted()").message,
        "can only sort numbers or strings, got list and list"
    );
    assert_eq!(
        error("[true, true].sorted()").message,
        "can only sort numbers or strings, got bool and bool"
    );
}

#[test]
fn min_by_and_max_by_take_any_key_that_sorts() {
    assert_eq!(
        shown("[[2, \"b\"], [2, \"a\"]].min_by(fn(v: list<any>) -> any { return v })"),
        "[2, \"a\"]"
    );
    assert_eq!(shown("[].max_by(fn(v) { return v })"), "none");
    assert_eq!(
        error("[1, 2].min_by(fn(v) { return none })").message,
        "can only sort numbers or strings, got none and none"
    );
}

#[test]
fn swap_and_fill_change_the_list() {
    assert_eq!(
        shown("let xs = [1, 2, 3]\nxs.swap(0, 2)\nxs.swap(1, 1)\nxs"),
        "[3, 2, 1]"
    );
    assert_eq!(shown("let xs = [1, 2]\nxs.fill(7)\nxs"), "[7, 7]");
    let wrong = error("let xs = [1, 2]\nxs.swap(0, 2)");
    assert_eq!(
        (wrong.line, wrong.message.as_str()),
        (2, "index 2 is out of range, the length is 2")
    );
}

#[test]
fn repeat_has_a_limit() {
    assert_eq!(shown("[true].repeat(2)"), "[true, true]");
    assert_eq!(shown("[1].repeat(0)"), "[]");
    assert_eq!(
        error("[1].repeat(-1)").message,
        "repeat needs a count of 0 or more, got -1"
    );
    assert_eq!(
        error("[1].repeat(100000001)").message,
        "repeat would make a list of more than 100 million items"
    );
}

#[test]
fn a_sorted_list_is_searched_and_added_to() {
    assert_eq!(
        shown(
            "let xs: list<number> = []\nfor n in [5, 1, 4, 1, 9] {\n    xs.insert_sorted(n)\n}\nxs"
        ),
        "[1, 1, 4, 5, 9]"
    );
    let found = "range(100).filter(fn(at: number) -> bool { return range(0, 100).binary_search(at) != at }).len()";
    assert_eq!(shown(found), "0");
    assert_eq!(shown("[\"a\", \"c\"].binary_search(\"b\")"), "none");
    assert_eq!(shown("[].binary_search(1)"), "none");
    assert_eq!(shown("[].is_sorted()"), "true");
    assert_eq!(
        error("let xs: list<any> = [\"a\"]\nxs.binary_search(1)").message,
        "can only sort numbers or strings, got string and number"
    );
}

#[test]
fn chance_keeps_every_item_once() {
    assert_eq!(
        shown(
            "let xs = range(200).map(fn(n: number) -> number { return n })\nlet before = xs.slice(0, 200)\nxs.shuffle()\n[xs == before, xs.sorted() == before]"
        ),
        "[false, true]"
    );
    assert_eq!(
        shown("let xs = range(200).sample(300)\n[xs.len(), xs.unique().len()]"),
        "[200, 200]"
    );
    assert_eq!(shown("range(9).sample(4).unique().len()"), "4");
    assert_eq!(
        shown(
            "range(300).map(fn(_: number) -> number { return [1, 2, 3].pick() ?? 0 }).unique().len()"
        ),
        "3"
    );
    assert_eq!(
        error("[1].sample(-1)").message,
        "sample needs a whole number of 0 or more, got -1"
    );
}
