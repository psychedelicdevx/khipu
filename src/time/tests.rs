use super::{civil, days};
use crate::testing::{boolean, error, number};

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
