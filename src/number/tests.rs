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

#[test]
fn numbers_are_written_as_asked() {
    for (call, written) in [
        ("(0).format(2)", "0.00"),
        ("(-0.001).format(2)", "0.00"),
        (
            "(-1234.5).format_with({ group: \".\", point: \",\" })",
            "-1.234,5",
        ),
        ("(123).format_with({ group: \",\" })", "123"),
        ("(-123456).format_with({ group: \" \" })", "-123 456"),
        (
            "(10).pow(21).format_with({ group: \",\" })",
            "1,000,000,000,000,000,000,000",
        ),
        ("(1 / 0).format(2)", "inf"),
        ("(1).percent(0)", "100%"),
        ("(-0.5).format(0)", "-1"),
        ("(0.045).format(2)", "0.04"),
        ("(0.375).format(2)", "0.38"),
    ] {
        assert_eq!(string(call), written, "{call}");
    }
    for (call, message) in [
        (
            "format(-1)",
            "'places' should be a whole number from 0 to 100, got -1",
        ),
        (
            "format_with({ group: 1 })",
            "'group' should be a string, got number",
        ),
        (
            "format_with({ digits: 1 })",
            "'digits' should be one of places, group and point, the options of format_with",
        ),
    ] {
        assert_eq!(error(&format!("(1).{call}")).message, message);
    }
}

#[test]
fn bases_go_both_ways() {
    for (text, base, n) in [
        ("0", 2, "0"),
        ("-FF", 16, "-255"),
        ("+zz", 36, "1295"),
        (" 777 ", 8, "511"),
        ("1fffffffffffff", 16, "9007199254740991"),
        ("20000000000000", 16, "none"),
        ("", 10, "none"),
        ("+-1", 10, "none"),
        ("1_0", 10, "none"),
        ("0x10", 16, "none"),
    ] {
        let call = format!("Number.parse(\"{text}\", {base})");
        assert_eq!(shown(&call), n, "{call}");
    }
    assert_eq!(string("(0).to_base(2)"), "0");
    assert_eq!(string("Number.max_whole().to_base(16)"), "1fffffffffffff");
    assert_eq!(
        error("(1).to_base(1)").message,
        "to_base needs a base from 2 to 36, got 1"
    );
    assert_eq!(
        error("Number.parse(\"1\", 37)").message,
        "Number.parse needs a base from 2 to 36, got 37"
    );
    assert_eq!(
        error("(0.5).to_base(2)").message,
        "to_base needs a whole number of at most 9007199254740991, got 0.5"
    );
}

#[test]
fn divisors_and_multiples() {
    assert_eq!(
        shown(
            "[Math.gcd(0, 5), Math.gcd(-12, 18), Math.gcd(0, 0), Math.lcm(0, 3), Math.lcm(-4, 6), Math.lcm(21, 6)]"
        ),
        "[5, 6, 0, 0, 12, 42]"
    );
    assert_eq!(
        error("Math.gcd(1.5, 2)").message,
        "gcd needs a whole number, got 1.5"
    );
    assert_eq!(
        shown("[Math.lerp(3, 7, 0), Math.lerp(3, 7, 1), Math.lerp(3, 7, 2)]"),
        "[3, 7, 11]"
    );
}

#[test]
fn a_seed_gives_the_published_numbers_of_splitmix64() {
    let first: Vec<u64> = (0..5).map(|n| super::split_mix(1_234_567, n)).collect();
    assert_eq!(
        first,
        [
            6_457_827_717_110_365_317,
            3_203_168_211_198_807_973,
            9_817_491_932_198_370_423,
            4_593_380_528_125_082_431,
            16_408_922_859_458_223_821,
        ]
    );
}

#[test]
fn a_whole_random_number_is_in_its_range() {
    assert_eq!(
        shown(
            "let r = Random.seed(3)\nlet rolls = range(500).map(fn(_: number) -> number { return r.int(-2, 2) })\nrolls.unique().sorted()"
        ),
        "[-2, -1, 0, 1, 2]"
    );
    assert_eq!(
        error("Random.seed(1).int(5, 1)").message,
        "int needs a whole number of 5 or more, got 1"
    );
    assert_eq!(
        error("Random.seed(1).int(0.5, 1)").message,
        "int needs a whole number, got 0.5"
    );
    assert_eq!(
        error("Random.seed(0.5)").message,
        "Random.seed needs a whole number of at most 9007199254740991, got 0.5"
    );
}

#[test]
fn a_seeded_shuffle_is_the_same_every_time() {
    assert_eq!(
        shown(
            "let made = range(2).map(fn(_: number) -> list<number> {\n    let r = Random.seed(9)\n    let xs = [1, 2, 3, 4, 5, 6, 7, 8]\n    r.shuffle(xs)\n    return xs.concat(r.sample(xs, 3)).concat([r.pick(xs) ?? 0])\n})\n[made[0] == made[1], made[0].take(8).sorted(), made[0].slice(8, 11).unique().len()]"
        ),
        "[true, [1, 2, 3, 4, 5, 6, 7, 8], 3]"
    );
}

#[test]
fn normal_numbers_have_their_mean_and_spread() {
    let source = "let r = Random.seed(5)\nlet drawn = range(20000).map(fn(_: number) -> number { return r.normal(100, 15) })\nlet mean = drawn.average() ?? 0\nlet spread = (drawn.sum_by(fn(n: number) -> number { return (n - mean) * (n - mean) }) / drawn.len()).sqrt()\nlet near = drawn.count(fn(n: number) -> bool { return (n - 100).abs() < 15 }) / drawn.len()\n[(mean - 100).abs() < 0.5, (spread - 15).abs() < 0.3, (near - 0.6827).abs() < 0.01]";
    assert_eq!(shown(source), "[true, true, true]");
}
