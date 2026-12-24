use super::{Kind, Reader, Table, Zone, read, rule_alone};
use crate::testing::{boolean, error, string};
use crate::time::days;

const ZURICH: &str = "CET-1CEST,M3.5.0,M10.5.0/3";

fn rule(text: &str) -> Zone {
    Zone::Table(std::sync::Arc::new(
        rule_alone("test", text.as_bytes()).unwrap(),
    ))
}

fn at(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> i64 {
    days(year, month, day) * 86_400 + hour * 3600 + minute * 60
}

fn file(version: u8, wide: usize, changes: &[(i64, u8)], footer: &str) -> Vec<u8> {
    let block = |wide: usize| {
        let mut out = b"TZif".to_vec();
        out.push(version);
        out.extend([0; 15]);
        for count in [0, 0, 0, changes.len() as u32, 2, 8] {
            out.extend(count.to_be_bytes());
        }
        for (from, _) in changes {
            out.extend(&from.to_be_bytes()[8 - wide..]);
        }
        out.extend(changes.iter().map(|(_, kind)| kind));
        for (offset, short) in [(-1800_i32, 0), (3600, 4)] {
            out.extend(offset.to_be_bytes());
            out.extend([0, short]);
        }
        out.extend(b"OLD\0CET\0");
        out
    };
    let mut out = block(4);
    if version != 0 {
        out.extend(block(wide));
        out.extend(format!("\n{footer}\n").bytes());
    }
    out
}

fn kind(offset: i64, short: &str) -> Kind {
    Kind {
        offset,
        short: short.to_string(),
    }
}

#[test]
fn a_file_gives_the_offset_of_every_time_before_between_and_after_its_changes() {
    let changes = [(-1_000_000, 1), (1_000_000, 0), (2_000_000, 1)];
    for (version, footer) in [(0, ""), (b'2', ""), (b'3', ZURICH)] {
        let table = read("test", &file(version, 8, &changes, footer)).unwrap();
        for (seconds, offset) in [
            (-9_000_000_000, -1800),
            (-1_000_001, -1800),
            (-1_000_000, 3600),
            (999_999, 3600),
            (1_000_000, -1800),
            (2_000_000, 3600),
        ] {
            assert_eq!(table.at(seconds).offset, offset, "{version} {seconds}");
        }
        let summer = if footer.is_empty() { 3600 } else { 7200 };
        assert_eq!(table.at(at(2500, 7, 1, 0, 0)).offset, summer);
    }
}

#[test]
fn a_damaged_file_is_refused_and_never_a_panic() {
    let whole = file(b'2', 8, &[(1000, 1), (2000, 0)], ZURICH);
    assert!(read("test", &whole).is_some());
    for end in 0..whole.len() - ZURICH.len() - 2 {
        assert!(read("test", &whole[..end]).is_none(), "{end}");
    }
    let mut state = 7_u32;
    for _ in 0..20_000 {
        let mut broken = whole.clone();
        for _ in 0..3 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let place = (state >> 8) as usize % broken.len();
            broken[place] = state as u8;
        }
        if let Some(table) = read("test", &broken) {
            for seconds in [i64::MIN / 4, -1, 0, 1500, 4_000_000_000, i64::MAX / 4] {
                let _: &Kind = table.at(seconds);
            }
        }
    }
    assert!(read("test", &file(b'2', 8, &[(2000, 1), (1000, 0)], "")).is_none());
    assert!(read("test", &file(b'2', 8, &[(2000, 7)], "")).is_none());
}

#[test]
fn a_rule_turns_the_clock_on_its_days() {
    let zurich = rule(ZURICH);
    assert_eq!(zurich.at(at(2026, 3, 29, 0, 59)), kind(3600, "CET"));
    assert_eq!(zurich.at(at(2026, 3, 29, 1, 0)), kind(7200, "CEST"));
    assert_eq!(zurich.at(at(2026, 10, 25, 0, 59)), kind(7200, "CEST"));
    assert_eq!(zurich.at(at(2026, 10, 25, 1, 0)), kind(3600, "CET"));
    let new_york = rule("EST5EDT,M3.2.0,M11.1.0");
    assert_eq!(new_york.at(at(2100, 3, 14, 6, 59)), kind(-18000, "EST"));
    assert_eq!(new_york.at(at(2100, 3, 14, 7, 0)), kind(-14400, "EDT"));
    let sydney = rule("AEST-10AEDT,M10.1.0,M4.1.0/3");
    assert_eq!(sydney.at(at(2026, 1, 1, 0, 0)).offset, 39600);
    assert_eq!(sydney.at(at(2026, 7, 1, 0, 0)).offset, 36000);
    assert_eq!(sydney.at(at(2026, 12, 31, 23, 0)).offset, 39600);
    let greenland = rule("<-02>2<-01>,M3.5.0/-1,M10.5.0/0");
    assert_eq!(greenland.at(at(2026, 3, 29, 0, 59)), kind(-7200, "-02"));
    assert_eq!(greenland.at(at(2026, 3, 29, 1, 0)), kind(-3600, "-01"));
    let counted = rule("AAA0BBB,J60/0,J61/0");
    assert_eq!(counted.at(at(2024, 3, 1, 12, 0)).short, "BBB");
    assert_eq!(counted.at(at(2024, 2, 29, 12, 0)).short, "AAA");
    let from_zero = rule("AAA0BBB,59/0,60/0");
    assert_eq!(from_zero.at(at(2024, 2, 29, 12, 0)).short, "BBB");
}

#[test]
fn text_that_is_no_rule_is_refused() {
    for text in [
        "",
        "CET",
        "C-1",
        "CET-1CEST",
        "CET-1CEST,M3.5.0",
        "CET-1CEST,M13.5.0,M10.5.0",
        "CET-1CEST,M3.6.0,M10.5.0",
        "CET-1CEST,J0,J5",
        "CET-1CEST,M3.5.0,M10.5.0/3 ",
        "<CET-1",
        "CET-999",
    ] {
        assert!(Reader(text).rule().is_none(), "{text}");
    }
}

#[test]
fn a_clock_time_that_comes_twice_or_never_has_one_moment() {
    let zurich = rule(ZURICH);
    let summer = at(2026, 10, 25, 0, 30);
    let twice = at(2026, 10, 25, 2, 30);
    assert_eq!(zurich.moment(twice, None), summer);
    assert_eq!(zurich.moment(twice, Some(3600)), summer + 3600);
    let never = at(2026, 3, 29, 2, 30);
    assert_eq!(zurich.moment(never, None), at(2026, 3, 29, 1, 30));
    assert_eq!(
        zurich.moment(at(2026, 7, 1, 12, 0), Some(3600)),
        at(2026, 7, 1, 10, 0)
    );
}

#[test]
fn every_clock_time_comes_back_from_its_moment() {
    for text in [
        ZURICH,
        "EST5EDT,M3.2.0,M11.1.0",
        "<-02>2<-01>,M3.5.0/-1,M10.5.0/0",
    ] {
        let zone = rule(text);
        for step in 0..35_040 {
            let moment = at(2027, 1, 1, 0, 0) + step * 900;
            let offset = zone.at(moment).offset;
            assert_eq!(zone.moment(moment + offset, Some(offset)), moment);
        }
    }
}

#[test]
fn offsets_are_zones_too() {
    let hours = |zone: &str| string(&format!("Time.at(0).in_zone(\"{zone}\").iso()"));
    assert_eq!(hours("+02:00"), "1970-01-01T02:00:00+02:00");
    assert_eq!(hours("-0530"), "1969-12-31T18:30:00-05:30");
    assert_eq!(hours("+01"), "1970-01-01T01:00:00+01:00");
    assert_eq!(hours("+00:00"), "1970-01-01T00:00:00Z");
    assert!(boolean("Time.at(0).in_zone(\"+00:00\").zone == \"UTC\""));
}

#[test]
fn a_zone_that_does_not_exist_is_an_error() {
    for name in [
        "Europe/Zurch",
        "",
        "../../../etc/passwd",
        "/etc/localtime",
        "Europe",
        "europe/Zurich",
        "Europe/",
        "+25:00",
        "Zone\0",
    ] {
        let wrong = error(&format!("let a = 1\nTime.at(0).in_zone(\"{name}\")"));
        assert_eq!(wrong.line, 2);
        assert!(
            wrong
                .message
                .starts_with(&format!("no time zone '{name}', ")),
            "{}",
            wrong.message
        );
    }
}

#[test]
fn the_zones_of_the_system_are_read() {
    if !std::path::Path::new("/usr/share/zoneinfo/Europe/Zurich").exists() {
        return;
    }
    assert_eq!(
        string("Time.at(1798126200).in_zone(\"Europe/Zurich\").iso()"),
        "2026-12-24T16:30:00+01:00"
    );
    assert_eq!(
        string("Time.date(2500, 7, 1).with_zone(\"Europe/Zurich\").format(\"HH:mm XXX z\")"),
        "00:00 +02:00 CEST"
    );
    assert_eq!(
        string("Time.date(1800, 7, 1).in_zone(\"Europe/Zurich\").iso()"),
        "1800-07-01T00:34:08+00:34:08"
    );
}

#[test]
fn the_table_of_a_rule_alone_has_its_name() {
    let table: Table = rule_alone("local", b"UTC0").unwrap();
    assert_eq!(table.at(0), &kind(0, "UTC"));
    assert_eq!(table.name, "local");
}

#[test]
fn a_system_without_zones_says_where_it_looked() {
    assert_eq!(
        super::files::inside(&["/nowhere/a", "/nowhere/b"], "Europe/Zurich").unwrap_err(),
        "no time zone 'Europe/Zurich', this system has none of the folders with time zones: /nowhere/a, /nowhere/b; UTC and offsets such as +02:00 always work"
    );
}
