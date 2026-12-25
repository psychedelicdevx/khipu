use crate::testing::{error, run};

fn shown(source: &str) -> String {
    run(source).unwrap().unwrap().to_string()
}

#[test]
fn a_merged_record_is_a_new_one() {
    assert_eq!(
        shown("let a = { x: 1, y: 2 }\nlet b = merge(a, { y: 3, z: 4 })\nb.x = 9\n[a, b]"),
        "[{x: 1, y: 2}, {x: 9, y: 3, z: 4}]"
    );
    assert_eq!(shown("merge({}, {})"), "{}");
    assert_eq!(shown("without({ a: 1, b: 2 }, [\"a\", \"c\"])"), "{b: 2}");
    assert_eq!(
        error("let n: any = 1\nmerge({}, n)").message,
        "merge needs a record, got number"
    );
    assert_eq!(
        error("let names: any = [1]\nwithout({}, names)").message,
        "without needs a string, got number"
    );
}
