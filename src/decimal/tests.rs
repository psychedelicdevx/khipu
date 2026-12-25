use crate::testing::{error, run};

fn shown(source: &str) -> String {
    run(source).unwrap().unwrap().to_string()
}

#[test]
fn text_becomes_a_decimal_without_zeros_at_the_end() {
    for (text, back) in [
        ("12.50", "12.5"),
        ("-0.050", "-0.05"),
        ("+3", "3"),
        ("0.00", "0"),
        ("-0.0", "0"),
        ("007.10", "7.1"),
        ("100", "100"),
        ("1000000000.000000001", "1000000000.000000001"),
    ] {
        let source = format!("(Decimal.parse(\"{text}\") ?? Decimal.of(9)).to_string()");
        assert_eq!(shown(&source), back);
    }
    for text in [
        "", ".", ".5", "5.", "1.2.3", "1e5", "-", "1,5", "- 1", "-.5",
    ] {
        assert_eq!(
            shown(&format!("Decimal.parse(\"{text}\")")),
            "none",
            "{text}"
        );
    }
}

#[test]
fn amounts_are_exact() {
    assert_eq!(
        shown(
            "let a = Decimal.of(0.1)\nlet b = Decimal.of(0.2)\n[a.add(b).to_string(), a.subtract(b).to_string(), a.multiply(b).to_string(), a.add(b) == Decimal.of(0.3), a.compare(b), a.negate().to_string()]"
        ),
        "[\"0.3\", \"-0.1\", \"0.02\", true, -1, \"-0.1\"]"
    );
    assert_eq!(
        shown("Decimal.of(10).multiply(Decimal.of(10)).to_string()"),
        "100"
    );
    assert_eq!(
        shown("Decimal.of(2.5).multiply(Decimal.of(4)).to_string()"),
        "10"
    );
    assert_eq!(
        shown("Decimal.of(9.95).add(Decimal.of(0.05)).to_string()"),
        "10"
    );
    assert_eq!(shown("Decimal.of(1).compare(Decimal.of(0.99))"), "1");
    assert_eq!(shown("Decimal.of(1234.5).to_number()"), "1234.5");
    assert_eq!(
        error("Decimal.of(0 / 0)").message,
        "Decimal.of needs a finite number, got NaN"
    );
    assert_eq!(
        error("Decimal { digits: \"1.\" }.negate()").message,
        "'digits' should be a decimal number as text, got \"1.\""
    );
}

#[test]
fn every_way_of_rounding() {
    let amounts = ["2.5", "3.5", "2.4", "2.6", "3", "-2.5", "-2.4", "-0.5"];
    for (rounding, expected) in [
        ("half_up", ["3", "4", "2", "3", "3", "-3", "-2", "-1"]),
        ("half_even", ["2", "4", "2", "3", "3", "-2", "-2", "0"]),
        ("up", ["3", "4", "3", "3", "3", "-3", "-3", "-1"]),
        ("down", ["2", "3", "2", "2", "3", "-2", "-2", "0"]),
        ("floor", ["2", "3", "2", "2", "3", "-3", "-3", "-1"]),
        ("ceiling", ["3", "4", "3", "3", "3", "-2", "-2", "0"]),
    ] {
        for (amount, expected) in amounts.iter().zip(expected) {
            let source = format!("Decimal.of({amount}).round(0, \"{rounding}\").to_string()");
            assert_eq!(shown(&source), expected, "{amount} {rounding}");
        }
    }
}

#[test]
fn division_has_the_places_asked_for() {
    for (a, b, places, expected) in [
        ("1", "3", 5, "0.33333"),
        ("2", "3", 5, "0.66667"),
        ("-2", "3", 0, "-1"),
        ("1", "0.003", 2, "333.33"),
        ("0.00001", "1000", 3, "0"),
        ("10", "4", 9, "2.5"),
    ] {
        let source =
            format!("Decimal.of({a}).divide(Decimal.of({b}), {places}, \"half_up\").to_string()");
        assert_eq!(shown(&source), expected, "{a} / {b}");
    }
    let one = "let one = Decimal.of(1)\n";
    for (call, message) in [
        (
            "divide(Decimal.of(0), 2, \"down\")",
            "divide needs a number other than 0 to divide by",
        ),
        (
            "round(-1, \"down\")",
            "'places' should be a whole number from 0 to 1000, got -1",
        ),
        (
            "round(1, \"nearest\")",
            "'rounding' should be half_up, half_even, up, down, floor or ceiling, got \"nearest\"",
        ),
    ] {
        assert_eq!(error(&format!("{one}one.{call}")).message, message);
    }
}

#[test]
fn an_amount_on_a_bill() {
    for (call, written) in [
        ("Decimal.of(0).format(2)", "0.00"),
        ("Decimal.of(-0.004).format(2)", "0.00"),
        ("Decimal.of(1.005).format(2)", "1.01"),
        (
            "Decimal.of(-1234567.891).format_with({ places: 2, group: \".\", point: \",\" })",
            "-1.234.567,89",
        ),
        ("Decimal.of(1234.5).format_with({})", "1234.5"),
        ("Decimal.of(7).format(0)", "7"),
    ] {
        assert_eq!(shown(call), written, "{call}");
    }
}
