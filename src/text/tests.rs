use crate::testing::{error, run, string};

fn shown(source: &str) -> String {
    run(source).unwrap().unwrap().to_string()
}

#[test]
fn trimming_one_end_leaves_the_other() {
    assert_eq!(string("\" \\n a b \\t\".trim_start()"), "a b \t");
    assert_eq!(string("\" \\n a b \\t\".trim_end()"), " \n a b");
}
