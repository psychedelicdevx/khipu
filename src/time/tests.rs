use super::{civil, days};
use crate::testing::{boolean, error, number, string};

#[test]
fn every_day_of_the_calendar_comes_back_and_follows_the_one_before() {
    let mut last = (0, 12, 31);
    for day in days(1, 1, 1)..days(10_000, 1, 1) {
        let (year, month, date) = civil(day);
        assert_eq!(days(year, month, date), day);
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let next = match last {
            (y, 12, 31) => (y + 1, 1, 1),
            (y, 2, 28) if y == year && leap => (y, 2, 29),
            (y, 2, 28 | 29) => (y, 3, 1),
            (y, m @ (4 | 6 | 9 | 11), 30) => (y, m + 1, 1),
            (y, m, 31) => (y, m + 1, 1),
            (y, m, d) => (y, m, d + 1),
        };
        assert_eq!((year, month, date), next);
        last = next;
    }
    assert_eq!(days(1970, 1, 1), 0);
    assert_eq!(last, (9999, 12, 31));
}

#[test]
fn a_time_shows_its_moment_as_a_calendar_does() {
    assert!(boolean(
        "let t = Time.at(951827696.789)\n[t.unix, t.year, t.month, t.day, t.hour, t.minute, t.second, t.millisecond] == [951827696.789, 2000, 2, 29, 12, 34, 56, 789]"
    ));
    assert!(boolean(
        "let t = Time.at(-0.001)\n[t.year, t.month, t.day, t.hour, t.second, t.millisecond] == [1969, 12, 31, 23, 59, 999]"
    ));
    assert!(boolean("Time.now().unix - Process.now() < 5"));
}

#[test]
fn a_time_outside_the_calendar_is_an_error() {
    let wrong = error("let a = 1\nTime.at(1000000000000)");
    assert_eq!(
        (wrong.message.as_str(), wrong.line),
        (
            "a Time needs a year from 1 to 9999, and 1000000000000 seconds from 1970 are outside them",
            2
        )
    );
}

#[test]
fn the_steady_clock_only_goes_forward() {
    assert!(boolean(
        "let a = Time.clock()\nlet b = Time.clock()\na >= 0 && b >= a"
    ));
    assert!(number("Time.measure(fn() { Time.sleep(0.05) })") >= 0.05);
}

fn iso(call: &str) -> String {
    string(&format!("({call}).iso()"))
}

#[test]
fn a_date_that_does_not_exist_is_an_error() {
    for (call, message) in [
        (
            "Time.date(2026, 2, 29)",
            "Time.date needs a day in February 2026 from 1 to 28, got 29",
        ),
        (
            "Time.date(2024, 2, 30)",
            "Time.date needs a day in February 2024 from 1 to 29, got 30",
        ),
        (
            "Time.date(2026, 13, 1)",
            "Time.date needs a month from 1 to 12, got 13",
        ),
        (
            "Time.date(0, 1, 1)",
            "Time.date needs a year from 1 to 9999, got 0",
        ),
        (
            "Time.date(2026, 1, 1.5)",
            "Time.date needs a day in January 2026 from 1 to 31, got 1.5",
        ),
        (
            "Time.at(0).with_time(24, 0, 0)",
            "with_time needs an hour from 0 to 23, got 24",
        ),
        (
            "Time.at(0).with_time(23, 60, 0)",
            "with_time needs a minute from 0 to 59, got 60",
        ),
        (
            "Time.at(0).with_time(23, 0, -1)",
            "with_time needs a second from 0 to 59, got -1",
        ),
        (
            "Time.at(0).add_days(0.5)",
            "add_days needs a whole number, got 0.5",
        ),
        (
            "Time.at(0).add_years(9000)",
            "add_years needs a number that stays in the years 1 to 9999, got 9000",
        ),
        (
            "Time.at(0).add_days(-1000000000000000)",
            "add_days needs a number that stays in the years 1 to 9999, got -1000000000000000",
        ),
        (
            "Time.date(9999, 12, 31).with_time(23, 0, 0).in_zone(\"+02:00\")",
            "a Time needs a year from 1 to 9999, and 253402297200 seconds from 1970 are outside them",
        ),
        (
            "Time.days_in_month(2026, 13)",
            "days_in_month requires month >= 1 && month <= 12 (year = 2026, month = 13)",
        ),
    ] {
        let wrong = error(&format!("let a = 1\n{call}"));
        assert_eq!((wrong.message.as_str(), wrong.line), (message, 2));
    }
}

#[test]
fn months_and_years_end_on_the_last_day_when_the_day_is_missing() {
    for (call, date) in [
        ("Time.date(2026, 1, 31).add_months(1)", "2026-02-28"),
        ("Time.date(2024, 1, 31).add_months(1)", "2024-02-29"),
        ("Time.date(2026, 3, 31).add_months(-1)", "2026-02-28"),
        ("Time.date(2026, 1, 31).add_months(2)", "2026-03-31"),
        ("Time.date(2026, 1, 15).add_months(-1)", "2025-12-15"),
        ("Time.date(2026, 1, 15).add_months(-25)", "2023-12-15"),
        ("Time.date(2024, 2, 29).add_years(1)", "2025-02-28"),
        ("Time.date(2024, 2, 29).add_years(4)", "2028-02-29"),
        ("Time.date(2026, 12, 24).add_days(8)", "2027-01-01"),
        ("Time.date(2024, 3, 1).add_days(-1)", "2024-02-29"),
    ] {
        assert_eq!(iso(call), format!("{date}T00:00:00Z"), "{call}");
    }
    assert_eq!(
        iso("Time.at(-0.5).add_months(1)"),
        "1970-01-31T23:59:59.500Z"
    );
}

#[test]
fn a_day_is_a_day_of_the_calendar_even_when_the_clock_turns() {
    if !std::path::Path::new("/usr/share/zoneinfo/Europe/Zurich").exists() {
        return;
    }
    let from = |date: &str, clock: &str, call: &str| {
        iso(&format!(
            "Time.date({date}).with_zone(\"Europe/Zurich\").with_time({clock}).{call}"
        ))
    };
    assert_eq!(
        from("2026, 3, 28", "12, 0, 0", "add_days(1)"),
        "2026-03-29T12:00:00+02:00"
    );
    assert_eq!(
        from("2026, 3, 28", "12, 0, 0", "add(86400)"),
        "2026-03-29T13:00:00+02:00"
    );
    assert_eq!(
        from("2026, 3, 28", "2, 30, 0", "add_days(1)"),
        "2026-03-29T03:30:00+02:00"
    );
    assert_eq!(
        from("2026, 10, 25", "12, 0, 0", "start_of_day()"),
        "2026-10-25T00:00:00+02:00"
    );
    assert_eq!(
        from("2026, 10, 25", "2, 30, 0", "add(3600).add_days(0)"),
        "2026-10-25T02:30:00+01:00"
    );
}

#[test]
fn a_time_goes_back_to_the_start_of_its_day_week_month_and_year() {
    let start = |unit: &str| {
        iso(&format!(
            "Time.date(2027, 1, 2).with_time(3, 4, 5).start_of_{unit}()"
        ))
    };
    assert_eq!(start("day"), "2027-01-02T00:00:00Z");
    assert_eq!(start("week"), "2026-12-28T00:00:00Z");
    assert_eq!(start("month"), "2027-01-01T00:00:00Z");
    assert_eq!(start("year"), "2027-01-01T00:00:00Z");
}

#[test]
fn weeks_follow_the_calendar_of_iso_8601() {
    for (date, weekday, week, year, day) in [
        ("2026, 12, 24", 4, 52, 2026, 358),
        ("2027, 1, 3", 7, 53, 2026, 3),
        ("2027, 1, 4", 1, 1, 2027, 4),
        ("2024, 12, 30", 1, 1, 2025, 365),
        ("2020, 12, 31", 4, 53, 2020, 366),
        ("2008, 12, 29", 1, 1, 2009, 364),
        ("1, 1, 1", 1, 1, 1, 1),
        ("9999, 12, 31", 5, 52, 9999, 365),
    ] {
        let of = |call: &str| number(&format!("Time.date({date}).{call}()"));
        assert_eq!(
            ["weekday", "week", "week_year", "day_of_year"].map(of),
            [weekday, week, year, day].map(f64::from),
            "{date}"
        );
    }
}

#[test]
fn a_difference_has_no_rest_from_the_arithmetic() {
    assert_eq!(
        number("Time.at(1798126200.3).since(Time.at(1798126200.1))"),
        0.2
    );
    assert!(boolean(
        "Time.at(5).in_zone(\"+02:00\").is_after(Time.at(4)) && !Time.at(5).is_before(Time.at(5))"
    ));
    assert_eq!(
        number("Time.date(2024, 3, 1).days_since(Time.date(2025, 3, 1))"),
        -365.0
    );
}

#[test]
fn every_letter_of_a_pattern_writes_its_part() {
    let shown = |clock: &str, pattern: &str| {
        string(&format!(
            "Time.date(2026, 3, 5).with_time({clock}).in_zone(\"+00:00\").format(\"{pattern}\")"
        ))
    };
    assert_eq!(
        shown("0, 7, 9", "yyyy yy MMMM MMM MM M dd d EEEE EEE"),
        "2026 26 March Mar 03 3 05 5 Thursday Thu"
    );
    assert_eq!(
        shown("0, 7, 9", "HH H hh h mm m ss s SSS a XXX z"),
        "00 0 12 12 07 7 09 9 000 AM Z UTC"
    );
    assert_eq!(shown("12, 0, 0", "h a"), "12 PM");
    assert_eq!(shown("23, 0, 0", "h a"), "11 PM");
    assert_eq!(
        shown("23, 0, 0", "'at' H 'o''clock' '' é"),
        "at 23 o'clock ' é"
    );
}

#[test]
fn a_pattern_that_makes_no_sense_is_an_error() {
    let parts = "yyyy yy MMMM MMM MM M dd d EEEE EEE HH H hh h mm m ss s SSS a XXX z";
    for (call, message) in [
        (
            "Time.at(0).format(\"YYYY-MM-DD\")",
            format!(
                "'YYYY' has no meaning in a time pattern, which is made of {parts}, and text between single quotes"
            ),
        ),
        (
            "Time.at(0).format(\"HH 'h\")",
            "a single quote is never closed in the time pattern \"HH 'h\"".to_string(),
        ),
        (
            "Time.parse_as(\"1\", \"z\")",
            "a time cannot be read by 'z', a zone's short name stands for several zones; read an offset with XXX".to_string(),
        ),
        (
            "Time.parse_as(\"1\", \"h:mm\")",
            "reading a time by \"h:mm\" needs both h and a, or H for hours from 0 to 23".to_string(),
        ),
    ] {
        let wrong = error(&format!("let a = 1\n{call}"));
        assert_eq!((wrong.message, wrong.line), (message, 2));
    }
}

#[test]
fn times_are_read_as_other_programs_write_them() {
    for (text, read) in [
        ("2026-12-24T15:30:00Z", "2026-12-24T15:30:00Z"),
        ("2026-12-24t15:30:00z", "2026-12-24T15:30:00Z"),
        (
            "2026-12-24T15:30:00.123456789+01:00",
            "2026-12-24T15:30:00.123+01:00",
        ),
        ("2026-12-24 15:30:00.5+00", "2026-12-24T15:30:00.500Z"),
        ("2026-12-24 15:30:00 -0530", "2026-12-24T15:30:00-05:30"),
        ("2026-12-24T15:30", "2026-12-24T15:30:00Z"),
        ("2026-12-24", "2026-12-24T00:00:00Z"),
        ("2016-12-31T23:59:60Z", "2017-01-01T00:00:00Z"),
        ("Thu, 24 Dec 2026 15:30:00 GMT", "2026-12-24T15:30:00Z"),
        ("24 Dec 2026 15:30 +0100", "2026-12-24T15:30:00+01:00"),
    ] {
        assert_eq!(
            string(&format!(
                "fn read(text: string) -> string {{\n    let t = Time.parse(text)\n    if t != none {{\n        return t.iso()\n    }}\n    return \"none\"\n}}\nread(\"{text}\")"
            )),
            read,
            "{text}"
        );
    }
}

#[test]
fn text_that_is_no_time_gives_none() {
    for text in [
        "",
        "yesterday",
        "2026",
        "2026-12",
        "2026-1-1",
        "2026-02-29",
        "2026-13-01",
        "0000-01-01",
        "2026-12-24T",
        "2026-12-24T24:00:00Z",
        "2026-12-24T15:60:00Z",
        "2026-12-24T15:30:60Z",
        "2026-12-24T15:30:00.Z",
        "2026-12-24T15:30:00+24:00",
        "2026-12-24T15:30:00Zulu",
        " 2026-12-24",
        "0001-01-01T00:00:00+01:00",
        "Fri, 24 Dec 2026 15:30:00 GMT",
        "Thu, 24 Dez 2026 15:30:00 GMT",
        "Thu, 24 Dec 2026 15:30:00",
        "２０２６-12-24",
        "24 Déc 2026 15:30 GMT",
    ] {
        assert!(
            boolean(&format!("Time.parse(\"{text}\") == none")),
            "{text}"
        );
    }
}

#[test]
fn what_a_pattern_wrote_it_reads_again() {
    for pattern in [
        "yyyy-MM-dd HH:mm:ss.SSS",
        "EEEE, d MMMM yyyy 'at' h:m:s.SSS a",
        "EEE dMMMyyyy H:mm:ss SSS XXX",
        "yyyyMMddHHmmssSSS",
    ] {
        for unix in [0.0, 951_827_696.789, 1_798_126_200.0, 4_102_444_799.999] {
            assert_eq!(
                number(&format!(
                    "Time.parse_as(Time.at({unix}).format(\"{pattern}\"), \"{pattern}\")?.unix ?? -1"
                )),
                unix,
                "{pattern}"
            );
        }
    }
    for (text, pattern) in [
        ("24.12", "dd.MM.yyyy"),
        ("24.12.2026 ", "dd.MM.yyyy"),
        ("4.12.2026", "dd.MM.yyyy"),
        ("13 PM", "h a"),
        ("Friday 24.12.2026", "EEEE dd.MM.yyyy"),
        ("1é", "h a"),
    ] {
        let source = format!("Time.parse_as(\"{text}\", \"{pattern}\") == none");
        assert!(boolean(&source), "{text}");
    }
}

#[test]
fn durations_are_written_and_read_for_people() {
    use super::text::{duration, parse_duration};
    for (seconds, shown) in [
        (0.0, "0s"),
        (7500.0, "2h 5m"),
        (90_061.5, "1d 1h 1m 1.5s"),
        (59.9996, "1m"),
        (60.0, "1m"),
        (0.25, "250ms"),
        (0.000_012_4, "0.012ms"),
        (0.999_999_9, "1s"),
        (1e-9, "0s"),
        (-7500.0, "-2h 5m"),
        (1e12, "11574074d 1h 46m 40s"),
    ] {
        assert_eq!(duration(seconds).unwrap(), shown);
    }
    for (text, seconds) in [
        ("2h 5m", 7500.0),
        ("2h5m", 7500.0),
        ("1.5h", 5400.0),
        ("-1d 1s", -86_401.0),
        ("250ms", 0.25),
        ("90m", 5400.0),
    ] {
        assert_eq!(parse_duration(text), Some(seconds), "{text}");
    }
    for text in [
        "",
        "-",
        "5",
        "5 m",
        "m",
        "5m 2h",
        "5m 5m",
        "5m ",
        "1.h",
        ".5h",
        "1..5h",
        "5x",
        "99999999999999d",
        "1h é",
    ] {
        assert_eq!(parse_duration(text), None, "{text}");
    }
    assert_eq!(
        error("Time.duration(1 / 0)").message,
        "Time.duration needs at most 1000000000000 seconds, got inf"
    );
}

#[test]
fn a_time_made_by_hand_with_impossible_numbers_is_no_panic() {
    let made = |year: &str, offset: &str| {
        format!(
            "Time {{ unix: 0, year: {year}, month: 1, day: 1, hour: 0, minute: 0, second: 0, millisecond: 0, offset: {offset}, zone: \"UTC\" }}"
        )
    };
    let huge = "9".repeat(40);
    assert_eq!(
        iso(&format!("{}.add_days(1)", made("1970", &huge))),
        "1970-01-02T00:00:00Z"
    );
    let wrong = error(&format!("{}.weekday()", made(&huge, "0")));
    assert!(
        wrong
            .message
            .starts_with("a Time needs a year from 0 to 10000, got "),
        "{}",
        wrong.message
    );
}

#[test]
fn two_digits_of_a_year_are_one_of_this_century() {
    assert_eq!(
        number("Time.parse_as(\"1.2.99\", \"d.M.yy\")?.year ?? 0"),
        2099.0
    );
}
