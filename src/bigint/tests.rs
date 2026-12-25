use super::Whole;
use crate::testing::{error, run};

fn shown(source: &str) -> String {
    run(source).unwrap().unwrap().to_string()
}

fn whole(text: &str) -> Whole {
    Whole::parse(text).unwrap()
}

fn numbers() -> Vec<Whole> {
    let mut found = vec![whole("0"), whole("1"), whole("-1")];
    let mut seed = 1u64;
    for size in [1, 8, 9, 10, 17, 18, 19, 40, 100, 400, 700, 1500] {
        for kind in 0..4 {
            let digits: String = (0..size)
                .map(|_| {
                    seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
                    match kind {
                        0 => '9',
                        1 => char::from(b'0' + u8::from(seed >> 62 == 0)),
                        _ => char::from(b'0' + (seed >> 60) as u8 % 10),
                    }
                })
                .collect();
            let sign = if kind == 3 { "-" } else { "" };
            found.push(whole(&format!("{sign}{digits}")));
        }
    }
    found
}

#[test]
fn text_comes_back_as_it_was_without_zeros_in_front() {
    for (text, back) in [
        ("0", "0"),
        ("-0", "0"),
        ("+007", "7"),
        ("-1000000000", "-1000000000"),
        ("000000000000000000012", "12"),
        (
            "123456789012345678901234567890",
            "123456789012345678901234567890",
        ),
    ] {
        assert_eq!(whole(text).to_string(), back);
    }
    for text in ["", "-", "+-1", "1.0", "1 2", "0x1", "１"] {
        assert!(Whole::parse(text).is_none(), "{text}");
    }
}

#[test]
fn what_is_added_can_be_taken_away() {
    let numbers = numbers();
    for a in &numbers {
        for b in &numbers {
            let sum = a.plus(b);
            assert_eq!(sum, b.plus(a));
            assert_eq!(&sum.plus(&b.negated()), a);
            assert_eq!(sum.order(a), b.order(&whole("0")));
        }
    }
}

#[test]
fn a_program_adds_large_numbers() {
    assert_eq!(
        shown(
            "let a = BigInt.of(Number.max_whole())\n[a.add(a).add(a).to_string(), a.subtract(a).to_string(), a.negate().to_string(), a.compare(a.negate())]"
        ),
        "[\"27021597764222973\", \"0\", \"-9007199254740991\", 1]"
    );
    assert_eq!(
        shown("BigInt.of((2).pow(100)).to_string()"),
        "1267650600228229401496703205376"
    );
    assert_eq!(shown("BigInt.of(0 * -1).to_string()"), "0");
    assert_eq!(shown("BigInt.parse(\"12a\")"), "none");
    assert_eq!(shown("BigInt.parse(\" -12 \") == BigInt.of(-12)"), "true");
    assert_eq!(
        error("BigInt.of(1.5)").message,
        "BigInt.of needs a whole number, got 1.5"
    );
    assert_eq!(
        error("BigInt.of(1 / 0)").message,
        "BigInt.of needs a whole number, got inf"
    );
    assert_eq!(
        error("let a = 1\nBigInt { digits: \"x\" }.add(BigInt.of(1))").message,
        "'digits' should be a whole number as text, got \"x\""
    );
    assert_eq!(
        error("BigInt.parse(\"1\".repeat(1000003))").message,
        "the result should be a number of at most 1000000 digits, got 1000003"
    );
}

#[test]
fn multiplying_in_parts_is_multiplying() {
    let numbers = numbers();
    let one = whole("1");
    for a in &numbers {
        for b in &numbers {
            let product = a.times(b);
            assert_eq!(product, b.times(a));
            assert_eq!(a.plus(&one).times(b), product.plus(b));
        }
    }
    assert_eq!(
        whole("-123456789012345678901234567890")
            .times(&whole("987654321098765432109876543210"))
            .to_string(),
        "-121932631137021795226185032733622923332237463801111263526900"
    );
    assert_eq!(
        whole(&"9".repeat(2000))
            .times(&whole(&"9".repeat(2000)))
            .to_string(),
        format!("{}8{}1", "9".repeat(1999), "0".repeat(1999))
    );
}

#[test]
fn a_quotient_and_its_remainder_make_the_number_again() {
    let numbers = numbers();
    for a in &numbers {
        for b in numbers.iter().filter(|b| !b.is_zero()) {
            let (quotient, rest) = a.over(b);
            assert_eq!(&quotient.times(b).plus(&rest), a, "{a} / {b}");
            assert!(super::compare(&rest.limbs, &b.limbs).is_lt(), "{a} / {b}");
            assert!(rest.is_zero() || rest.negative == a.negative);
            assert_eq!(a.times(b).over(b), (a.clone(), whole("0")));
        }
    }
}

#[test]
fn a_guess_that_is_one_too_large_is_put_right() {
    let base = "000000000";
    for (a, b) in [
        (
            format!("500000000{base}{base}{base}"),
            format!("500000000{base}000000001"),
        ),
        (
            format!("499999999999999999{base}000000003"),
            format!("500000000{base}000000003"),
        ),
        (
            format!("1{base}{base}{base}{base}"),
            format!("999999999999999999{base}"),
        ),
    ] {
        let (a, b) = (whole(&a), whole(&b));
        let (quotient, rest) = a.over(&b);
        assert_eq!(quotient.times(&b).plus(&rest), a);
        assert!(super::compare(&rest.limbs, &b.limbs).is_lt());
    }
}

#[test]
fn a_program_divides_large_numbers() {
    assert_eq!(
        shown(
            "let a = BigInt.of(-7)\nlet b = BigInt.of(2)\n[a.divide(b).to_string(), a.remainder(b).to_string(), -7 % 2]"
        ),
        "[\"-3\", \"-1\", -1]"
    );
    assert_eq!(shown("BigInt.of(-12).gcd(BigInt.of(18)).to_string()"), "6");
    assert_eq!(shown("BigInt.of(0).gcd(BigInt.of(0)).to_string()"), "0");
    let wrong = error("let a = BigInt.of(1)\na.divide(BigInt.of(0))");
    assert_eq!(
        (wrong.line, wrong.message.as_str()),
        (2, "divide needs a number other than 0 to divide by")
    );
}

#[test]
fn powers() {
    let two = "let two = BigInt.of(2)\n";
    assert_eq!(
        shown(&format!("{two}two.power(100).to_string()")),
        "1267650600228229401496703205376"
    );
    assert_eq!(shown("BigInt.of(-3).power(3).to_string()"), "-27");
    assert_eq!(shown("BigInt.of(0).power(0).to_string()"), "1");
    assert_eq!(shown("BigInt.of(0).power(9).to_string()"), "0");
    assert_eq!(
        shown("BigInt.of(-1).power(9007199254740991).to_string()"),
        "-1"
    );
    for (call, message) in [
        (
            "power(-1)",
            "power needs a whole number of 0 or more, got -1",
        ),
        (
            "power(9999999)",
            "power would make a number of more than 1000000 digits",
        ),
        (
            "power_mod(BigInt.of(-1), two)",
            "power_mod needs an exponent of 0 or more, got -1",
        ),
        (
            "power_mod(two, BigInt.of(0))",
            "power_mod needs a modulus above 0, got 0",
        ),
        (
            "power_mod(two, two.power(20000))",
            "power_mod needs numbers of at most 5000 digits",
        ),
    ] {
        assert_eq!(error(&format!("{two}two.{call}")).message, message);
    }
}

#[test]
fn powers_within_a_modulus_follow_fermat() {
    let prime = "let p = BigInt.of(2).power(521).subtract(BigInt.of(1))\nlet one = BigInt.of(1)\n";
    assert_eq!(
        shown(&format!(
            "{prime}[BigInt.of(-5).power_mod(p.subtract(one), p) == one, BigInt.of(3).power_mod(p, p) == BigInt.of(3), one.power_mod(one, one).to_string()]"
        )),
        "[true, true, \"0\"]"
    );
}
