use crate::testing::{error, run, string};

fn shown(source: &str) -> String {
    run(source).unwrap().unwrap().to_string()
}

#[test]
fn functions_that_undo_others_name_what_they_cannot_take() {
    for (call, message) in [
        ("asin(2)", "asin needs a number from -1 to 1, got 2"),
        ("acos(-2)", "acos needs a number from -1 to 1, got -2"),
        ("acosh(0)", "acosh needs a number of 1 or more, got 0"),
        ("atanh(1)", "atanh needs a number between -1 and 1, got 1"),
        ("log2(0)", "log2 needs a number above 0, got 0"),
        ("log10(-1)", "log10 needs a number above 0, got -1"),
    ] {
        let wrong = error(&format!("let a = 1\nMath.{call}"));
        assert_eq!((wrong.line, wrong.message.as_str()), (2, message));
    }
    for name in ["sin", "sinh", "tan", "tanh"] {
        let back = format!("(Math.a{name}(Math.{name}(0.5)) - 0.5).abs() < 0.000001");
        assert_eq!(shown(&back), "true", "{name}");
    }
    assert_eq!(
        shown("(Math.acosh(Math.cosh(2)) - 2).abs() < 0.000001"),
        "true"
    );
}
