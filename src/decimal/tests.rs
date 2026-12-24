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
