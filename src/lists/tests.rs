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
