use crate::testing::{error, run, string};

fn shown(source: &str) -> String {
    run(source).unwrap().unwrap().to_string()
}

#[test]
fn trimming_one_end_leaves_the_other() {
    assert_eq!(string("\" \\n a b \\t\".trim_start()"), "a b \t");
    assert_eq!(string("\" \\n a b \\t\".trim_end()"), " \n a b");
}

#[test]
fn a_prefix_is_taken_off_once_and_counted_in_characters() {
    assert_eq!(string("\"éééa\".strip_prefix(\"é\")"), "ééa");
    assert_eq!(string("\"aéé\".strip_suffix(\"é\")"), "aé");
    assert_eq!(string("\"a\".strip_suffix(\"\")"), "a");
    assert_eq!(string("\"ab\".strip_prefix(\"ab\")"), "");
}
