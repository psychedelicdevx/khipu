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

#[test]
fn kinds_of_numbers() {
    let asked = "fn(n: number) -> list<any> { return [n.is_whole(), n.is_finite(), n.is_nan()] }";
    assert_eq!(
        shown(&format!(
            "[1 / 0, 0 / 0, -0, 1.5, (2).pow(80)].map({asked})"
        )),
        "[[false, false, false], [false, false, true], [true, true, false], [false, true, false], [true, true, false]]"
    );
    assert_eq!(shown("(0 / 0).sign()"), "NaN");
}

#[test]
fn rounding_to_places_takes_a_half_away_from_zero() {
    for (call, rounded) in [
        ("(2.5).round_to(0)", "3"),
        ("(0.125).round_to(2)", "0.13"),
        ("(-0.125).round_to(2)", "-0.13"),
        ("(1.005).round_to(2)", "1"),
        ("(-0.001).round_to(2)", "0"),
        ("(149).round_to(-2)", "100"),
        ("(149).round_to(-999)", "0"),
        ("(0.1).round_to(999)", "0.1"),
        ("(1 / 0).round_to(2)", "inf"),
        ("(0 / 0).round_to(2)", "NaN"),
    ] {
        assert_eq!(shown(call), rounded, "{call}");
    }
    assert_eq!(
        error("(1).round_to(0.5)").message,
        "round_to needs a whole number, got 0.5"
    );
}
