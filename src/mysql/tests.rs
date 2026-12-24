use std::io::{Cursor, Read, Write};
use std::sync::{Arc, Mutex};

use super::connection::{Connection, parse};
use super::messages::{self as wire, Column};
use super::types;
use crate::db;
use crate::testing::{error, run_in};
use crate::value::Value;

struct Script {
    input: Cursor<Vec<u8>>,
    output: Arc<Mutex<Vec<u8>>>,
}

impl Read for Script {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.input.read(buf)
    }
}

impl Write for Script {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.output.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const NONCE: &[u8; 20] = b"abcdefghijklmnopqrst";
const NATIVE_ANSWER: &str = "8817c50fa779daef010ee7577825b0847df9842e";
const CACHING_ANSWER: &str = "c76e2898612a4cf042c77fa8c4702c4c64c0c2c557c53c4d75595aaa6abae809";
const OK: [u8; 7] = [0, 0, 0, 2, 0, 0, 0];

fn hello(plugin: &str) -> wire::Greeting {
    let mut body = vec![10];
    body.extend(b"8.4.0\0");
    body.extend(7u32.to_le_bytes());
    body.extend(&NONCE[..8]);
    body.push(0);
    body.extend([0xff, 0xff, 45, 2, 0, 0xff, 0xff, 21]);
    body.extend([0; 10]);
    body.extend(&NONCE[8..]);
    body.push(0);
    body.extend(plugin.as_bytes());
    body.push(0);
    wire::greeting(&body).unwrap()
}

fn answers(first: u8, bodies: &[&[u8]]) -> Vec<u8> {
    let mut sequence = first;
    bodies
        .iter()
        .flat_map(|body| wire::packets(body, &mut sequence))
        .collect()
}

fn scripted(
    plugin: &str,
    options: &str,
    replies: &[Vec<u8>],
) -> (Result<Connection, String>, Arc<Mutex<Vec<u8>>>) {
    let output = Arc::new(Mutex::new(Vec::new()));
    let script = Script {
        input: Cursor::new(replies.concat()),
        output: output.clone(),
    };
    let config = parse(&format!("mysql://ada:secret@localhost/app?{options}")).unwrap();
    let connection = Connection::over(Box::new(script), &config, &hello(plugin), 1);
    (connection, output)
}

fn signed_in(replies: &[Vec<u8>]) -> Connection {
    let mut all = vec![answers(2, &[&OK]), answers(1, &[&OK])];
    all.extend_from_slice(replies);
    scripted("mysql_native_password", "", &all).0.unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn column(name: &str, kind: u8) -> Column {
    Column {
        name: name.into(),
        kind,
        charset: 45,
        length: 11,
        unsigned: false,
    }
}

fn described(name: &str, kind: u8) -> Vec<u8> {
    let mut body = vec![3];
    body.extend(b"def");
    body.extend([0, 0, 0]);
    body.push(name.len() as u8);
    body.extend(name.as_bytes());
    body.extend([0, 0x0c, 45, 0, 11, 0, 0, 0, kind, 0, 0, 0, 0, 0]);
    body
}

#[test]
fn a_url_gives_the_port_of_mysql_and_leaves_out_a_database_that_is_not_named() {
    let config = parse("mysql://ada:p%40ss@db.example/shop").unwrap();
    assert_eq!((config.port, config.tls), (3306, true));
    assert_eq!(
        (config.password.as_str(), config.database.as_str()),
        ("p@ss", "shop")
    );
    assert_eq!(
        parse("mariadb://ada@h:3307").unwrap().place(),
        "h:3307/".to_string()
    );
    assert_eq!(
        parse("postgres://ada:secret@h/db").unwrap_err(),
        "a database URL should start with mysql://, got 'postgres'"
    );
}

#[test]
fn a_long_message_is_split_into_packets_and_put_together_again() {
    for size in [0, 5, 0xff_fffe, 0xff_ffff, 0x100_0003] {
        let body: Vec<u8> = (0..size).map(|n| n as u8).collect();
        let mut sent = 3;
        let bytes = wire::packets(&body, &mut sent);
        let mut read = 3;
        assert!(wire::read(&mut Cursor::new(bytes), &mut read).unwrap() == body);
        assert_eq!((sent, read), (4 + u8::from(size >= 0xff_ffff), sent));
    }
    let mut late = 1;
    assert_eq!(
        wire::read(&mut Cursor::new([1, 0, 0, 0, 9]), &mut late)
            .unwrap_err()
            .to_string(),
        "the server sent its messages out of order"
    );
}

#[test]
fn the_password_is_answered_as_each_method_asks() {
    for (plugin, answer) in [
        ("mysql_native_password", NATIVE_ANSWER),
        ("caching_sha2_password", CACHING_ANSWER),
    ] {
        let (connection, output) = scripted(plugin, "", &[answers(2, &[&OK]), answers(1, &[&OK])]);
        connection.unwrap();
        let sent = output.lock().unwrap().clone();
        assert!(hex(&sent).contains(answer), "{plugin}");
        assert!(!String::from_utf8_lossy(&sent).contains("secret"));
    }
}

#[test]
fn a_server_may_change_the_method_and_the_nonce() {
    let mut switch = b"\xfemysql_native_password\0".to_vec();
    switch.extend(NONCE);
    switch.push(0);
    let replies = [
        answers(2, &[&switch]),
        answers(4, &[&OK]),
        answers(1, &[&OK]),
    ];
    let (connection, output) = scripted("caching_sha2_password", "", &replies);
    connection.unwrap();
    assert!(hex(&output.lock().unwrap()).contains(NATIVE_ANSWER));
}

#[test]
fn the_password_itself_is_sent_only_over_tls() {
    let replies = [
        answers(2, &[&[1, 4]]),
        answers(4, &[&OK]),
        answers(1, &[&OK]),
    ];
    let (connection, output) = scripted("caching_sha2_password", "", &replies);
    connection.unwrap();
    assert!(String::from_utf8_lossy(&output.lock().unwrap()).contains("secret\0"));

    let replies = [answers(2, &[&[1, 4]]), answers(4, &[b"\x01not a key"])];
    let (connection, output) = scripted("caching_sha2_password", "sslmode=disable", &replies);
    assert_eq!(
        connection.err().unwrap(),
        "the server sent a public key that cannot be read"
    );
    assert!(!String::from_utf8_lossy(&output.lock().unwrap()).contains("secret"));
}

#[test]
fn a_method_khipu_does_not_know_and_a_refusal_are_errors() {
    let refused = |reply: &[u8]| {
        scripted("caching_sha2_password", "", &[answers(2, &[reply])])
            .0
            .err()
            .unwrap()
    };
    assert_eq!(
        refused(b"\xfemysql_clear_password\0"),
        "the server asked for the sign-in method mysql_clear_password, but khipu signs in only with caching_sha2_password and mysql_native_password"
    );
    assert_eq!(
        refused(b"\xff\x15\x04#28000Access denied for user 'ada'@'localhost'"),
        "mysql error 1045: Access denied for user 'ada'@'localhost'"
    );
    assert_eq!(refused(&[9]), "the server did not finish authentication");
    assert_eq!(
        wire::greeting(b"\xff\x10\x04Too many connections")
            .err()
            .unwrap(),
        "mysql error 1040: Too many connections"
    );
    assert_eq!(
        wire::greeting(&[9, 1]).err().unwrap(),
        "the server does not speak the MySQL protocol, version 10"
    );
    assert_eq!(
        wire::greeting(&[10, 1]).err().unwrap(),
        "the server sent a malformed greeting"
    );
}

#[test]
fn dollar_parameters_become_question_marks_in_the_order_they_are_used() {
    let cases = [
        ("select $2, $1, $2", "select ?, ?, ?", vec![1, 0, 1]),
        (
            "select '$1', \"it''s $1\", `$1`, $1",
            "select '$1', \"it''s $1\", `$1`, ?",
            vec![0],
        ),
        ("select 'it\\'s $1', $1", "select 'it\\'s $1', ?", vec![0]),
        ("select 1 -- $1 ?\n + $1", "select 1 -- $1 ?\n + ?", vec![0]),
        (
            "select 1 # $1\n + $1 /* $1 ? */",
            "select 1 # $1\n + ? /* $1 ? */",
            vec![0],
        ),
        ("select 5--$1", "select 5--?", vec![0]),
        (
            "select a$1, é$1, $$ from t",
            "select a$1, é$1, $$ from t",
            vec![],
        ),
        ("select 'open $1", "select 'open $1", vec![]),
        ("select /* open $1", "select /* open $1", vec![]),
    ];
    for (sql, text, order) in cases {
        assert_eq!(
            types::translate(sql, true),
            Ok((text.to_string(), order)),
            "{sql}"
        );
    }
    assert_eq!(
        types::translate("select '\\', $1", false).unwrap(),
        ("select '\\', ?".to_string(), vec![0])
    );
    for (sql, expected) in [
        (
            "select ?",
            "the query has a ?; parameters are written $1, $2 and so on",
        ),
        (
            "select $0",
            "the query has no $0; parameters are written $1, $2 and so on",
        ),
    ] {
        assert_eq!(types::translate(sql, true).unwrap_err(), expected);
    }
    assert_eq!(types::expect(&[1, 0, 1], 2), Ok(()));
    assert_eq!(
        types::expect(&[0], 0).unwrap_err(),
        "the query has 1 parameters, got 0"
    );
    assert_eq!(
        types::expect(&[1], 2).unwrap_err(),
        "the query has no $1; parameters are written $1, $2 and so on"
    );
}

#[test]
fn a_row_that_is_cut_off_is_an_error_and_never_a_panic() {
    let columns = [column("a", 8), column("b", 253), column("c", 12)];
    let mut whole = vec![0, 0];
    whole.extend(7i64.to_le_bytes());
    whole.extend(b"\x02hi");
    whole.extend([11, 234, 7, 12, 6, 19, 22, 33]);
    whole.extend(500_000u32.to_le_bytes());
    assert_eq!(
        types::binary_row(&columns, &whole).unwrap().to_string(),
        r#"{a: 7, b: "hi", c: "2026-12-06 19:22:33.5"}"#
    );
    for len in 0..whole.len() {
        assert_eq!(
            types::binary_row(&columns, &whole[..len]).unwrap_err(),
            "the server sent a malformed row"
        );
    }
}

#[test]
fn a_column_that_does_not_fit_is_an_error_naming_it() {
    let mut flag = column("done", 1);
    flag.length = 1;
    assert_eq!(
        types::binary_row(&[flag], &[0, 0, 5]).unwrap_err(),
        "column 'done' should be a bool, got '5'"
    );
    assert_eq!(
        types::binary_row(&[column("area", 255)], &[0, 0, 1, 0]).unwrap_err(),
        "column 'area' has type 255 (geometry), which khipu does not read; turn it into text in the query, as in cast(area as char)"
    );
}

#[test]
fn a_parameter_that_mysql_cannot_hold_is_an_error_naming_it() {
    let refused = |value: Value| types::params(&[value], &[0]).err().unwrap();
    assert_eq!(
        refused(Value::Number(f64::NAN)),
        "parameter $1 is a number that is not finite, which cannot be sent to the database"
    );
}

const OPEN: [u8; 7] = [0, 0, 0, 3, 0, 0, 0];
const ENDED: &str = "the transaction had already ended: MySQL ends one at some errors, such as a deadlock, and at a statement such as create, alter or drop";

fn failing_with(refusal: &[u8], replies: &[Vec<u8>]) -> (Connection, Arc<Mutex<Vec<u8>>>) {
    let mut all = vec![
        answers(2, &[&OK]),
        answers(1, &[&OK]),
        answers(1, &[&OPEN]),
        answers(1, &[refusal]),
    ];
    all.extend_from_slice(replies);
    let (connection, output) = scripted("mysql_native_password", "", &all);
    let mut connection = connection.unwrap();
    connection.begin().unwrap();
    assert_eq!(
        connection.run("insert into t values (1)", &[]).err(),
        Some(wire::failure(refusal))
    );
    output.lock().unwrap().clear();
    (connection, output)
}

const PING: [u8; 5] = [1, 0, 0, 0, 0x0e];

#[test]
fn after_an_error_that_ended_the_transaction_nothing_commits_by_itself() {
    for refusal in [
        b"\xff\xbd\x04#40001Deadlock found".as_slice(),
        b"\xff\xb5\x04#HY000Lock wait timeout exceeded",
        b"\xff\x1a\x04#42S01Table 't' already exists",
    ] {
        let (mut connection, output) = failing_with(refusal, &[answers(1, &[&OK])]);
        assert_eq!(
            connection.run("update t set n = 1", &[]).err().unwrap(),
            ENDED
        );
        assert_eq!(connection.finish(true).unwrap_err(), ENDED);
        assert!(connection.reusable());
        assert_eq!(*output.lock().unwrap(), PING);
    }
}

#[test]
fn after_an_error_that_left_the_transaction_open_it_goes_on() {
    let (mut connection, output) = failing_with(
        b"\xff\x26\x04#23000Duplicate entry",
        &[
            answers(1, &[&OPEN]),
            answers(1, &[&[0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]]),
            answers(1, &[&[0, 1, 0, 3, 0, 0, 0]]),
            answers(1, &[&OK]),
        ],
    );
    let changed = connection.run("update t set n = 1", &[]).unwrap();
    assert_eq!(changed.count, 1.0);
    connection.finish(true).unwrap();
    assert!(connection.reusable());
    let sent = output.lock().unwrap().clone();
    assert_eq!(sent[..5], PING);
    assert_eq!(sent.iter().filter(|byte| **byte == 0x0e).count(), 1);
    assert!(String::from_utf8_lossy(&sent).ends_with("commit"));
}

#[test]
fn a_connection_is_asked_after_an_error_before_it_goes_back_to_the_pool() {
    let refusal: &[u8] = b"\xff\x26\x04#23000Duplicate entry";
    let given_back = |replies: &[Vec<u8>]| {
        let mut all = vec![answers(1, &[refusal])];
        all.extend_from_slice(replies);
        let mut connection = signed_in(&all);
        assert!(connection.run("insert into t values (1)", &[]).is_err());
        (connection.reusable(), connection.broken)
    };
    assert_eq!(given_back(&[answers(1, &[&OK])]), (true, false));
    assert_eq!(given_back(&[answers(1, &[&OPEN])]), (false, false));
    assert_eq!(given_back(&[answers(1, &[refusal])]), (false, true));
    assert_eq!(given_back(&[]), (false, true));
}

#[test]
fn a_transaction_whose_server_does_not_answer_after_an_error_is_over() {
    let refusal: &[u8] = b"\xff\x26\x04#23000Duplicate entry";
    let (mut connection, output) = failing_with(refusal, &[]);
    let mut next = || connection.run("select 1", &[]).err().unwrap();
    assert!(next().starts_with("lost the connection to the database: "));
    assert_eq!(
        next(),
        "lost the connection to the database earlier in this transaction"
    );
    assert!(connection.finish(true).is_err());
    assert!(!connection.reusable());
    assert_eq!(*output.lock().unwrap(), PING);
}

#[test]
fn a_server_that_asks_for_a_file_or_sends_nonsense_is_refused() {
    let mut connection = signed_in(&[answers(1, &[b"\xfb/etc/passwd"])]);
    assert_eq!(
        connection.simple("select 1").err().unwrap(),
        "the server asked for a local file, which khipu never sends"
    );
    assert!(connection.broken);
    let mut connection = signed_in(&[answers(1, &[&[1], &[1, 2, 3]])]);
    assert_eq!(
        connection.simple("select 1").err().unwrap(),
        "the server sent a malformed answer"
    );
    assert!(connection.broken);
}

#[test]
fn a_column_that_cannot_be_read_leaves_the_connection_usable() {
    let end: &[u8] = &[0xfe, 0, 0, 2, 0];
    let rows = |kind: u8| {
        answers(
            1,
            &[&[1], &described("n", kind), end, b"\x011", b"\x012", end],
        )
    };
    let mut connection = signed_in(&[rows(255), rows(8)]);
    assert!(
        connection
            .simple("a")
            .err()
            .unwrap()
            .starts_with("column 'n' has type 255")
    );
    assert_eq!(connection.simple("b").unwrap().rows.len(), 2);
}

#[test]
fn the_module_reports_a_wrong_url_at_the_line_of_the_call() {
    let bad = error("let x = 1\nlet db = Mysql.connect(\"postgres://ada:secret@h/db\")");
    assert_eq!(
        (bad.line, bad.message.as_str()),
        (
            2,
            "a database URL should start with mysql://, got 'postgres'"
        )
    );
}

const ROUND_TRIP: &str = r#"
db.execute("drop table if exists khipu_kinds", [])
db.execute("create table khipu_kinds (t text, v varchar(10), c char(3), i1 tinyint, i2 smallint, i3 mediumint, i4 int, i8 bigint, u8 bigint unsigned, f4 float, f8 double, num decimal(10, 3), b boolean, by1 blob, by2 varbinary(9), dt datetime(6), dt0 datetime, ts timestamp, d date, tm time(3), y year, bits bit(12), e enum('red', 'blue'), s set('a', 'b'), j json, nothing text)", [])
let added = db.execute("insert into khipu_kinds values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, b'101010101010', $22, $23, $24, $25)", ["héllo 🎈", "short", "abc", -7, -300, 70000, 2147483647, -9007199254740991, 9007199254740991, 0.1, 0.1, 12345.678, true, bytes([0, 104, 255]), bytes([1]), "2026-12-06 19:22:33.5", "2026-12-06 19:22:33", "2026-12-06 19:22:34", "2026-12-06", "-26:03:04.25", 2026, "blue", "a,b", { a: [1, none] }, none])
assert_eq(added, 1)
let row = db.one("select * from khipu_kinds", [])
assert_eq([row.t, row.v, row.c], ["héllo 🎈", "short", "abc"])
assert_eq([row.i1, row.i2, row.i3, row.i4, row.i8, row.u8], [-7, -300, 70000, 2147483647, -9007199254740991, 9007199254740991])
assert_eq([row.f4, row.f8, row.num], [0.1, 0.1, 12345.678])
assert_eq(row.b, true)
assert_eq([row.by1, row.by2], [bytes([0, 104, 255]), bytes([1])])
assert_eq([row.dt, row.dt0, row.ts, row.d, row.tm], ["2026-12-06 19:22:33.5", "2026-12-06 19:22:33", "2026-12-06 19:22:34", "2026-12-06", "-26:03:04.25"])
assert_eq([row.y, row.bits], [2026, 2730])
assert_eq([row.e, row.s], ["blue", "a,b"])
assert_eq(row.nothing, none)
assert_eq(db.query("select t from khipu_kinds where v = $1 and i4 > $2 and $1 = v", ["short", 5]).len(), 1)
assert_eq(db.one("select $1 as echoed", ["it's; drop table x --"]).echoed, "it's; drop table x --")
assert_eq(db.execute("update khipu_kinds set v = 'short'", []), 1)
assert_eq(db.execute("select * from khipu_kinds", []), 1)
let long = "x".repeat(17000000)
if db.one("select @@max_allowed_packet as n", []).n > 20000000 {
    assert_eq(db.one("select length($1) as n, $1 as back", [long]), { n: 17000000, back: long })
}
assert_eq(db.execute("drop table khipu_kinds", []), 0)
"#;

fn servers() -> Vec<String> {
    let found: Vec<String> = ["KHIPU_MYSQL_URL", "KHIPU_MARIADB_URL"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .collect();
    if found.is_empty() {
        println!("skipped: set KHIPU_MYSQL_URL or KHIPU_MARIADB_URL to run against a real server");
    }
    found
}

#[test]
fn a_real_server_round_trips_every_type_rolls_back_and_returns_connections() {
    for url in servers() {
        let mut interpreter = crate::interpreter::Interpreter::new();
        let mut run = |source: &str| run_in(&mut interpreter, source);
        run(&format!("let db = Mysql.connect(\"{url}\")")).unwrap();
        if let Err(error) = run(ROUND_TRIP) {
            panic!("line {}: {}", error.line, error.message);
        }
        run("db.execute(\"drop table if exists khipu_rollback\", [])\ndb.execute(\"create table khipu_rollback (n int primary key)\", [])").unwrap();
        let id = db::pool::connect("mysql", &url).unwrap().0;
        let before = db::pool::counts(id);
        let error = run("db.transaction(fn(inside: Database) -> any {\n    inside.execute(\"insert into khipu_rollback values ($1)\", [1])\n    return inside.execute(\"insert into khipu_missing values (1)\", [])\n})")
            .unwrap_err();
        assert!(
            error.message.starts_with("mysql error 1146: Table '")
                && error.message.ends_with("khipu_missing' doesn't exist"),
            "{}",
            error.message
        );
        assert_eq!(error.line, 3);
        assert_eq!(db::pool::counts(id), before);
        run("db.transaction(fn(inside: Database) -> any {\n    inside.execute(\"insert into khipu_rollback values ($1)\", [2])\n    return inside.one(\"select last_insert_id() as id\", [])\n})\nassert_eq(db.query(\"select n from khipu_rollback\", []), [{ n: 2 }])").unwrap();
        assert!(
            run("db.execute(\"insert into khipu_rollback values ($1)\", [2])")
                .unwrap_err()
                .message
                .starts_with("mysql error 1062: Duplicate entry '2'")
        );
        assert_eq!(
            run("db.transaction(fn(inside: Database) -> any {\n    inside.execute(\"create table if not exists khipu_rollback (n int)\", [])\n    return inside.execute(\"insert into khipu_rollback values (3)\", [])\n})").unwrap_err().message,
            "the transaction had already ended: MySQL ends one at some errors, such as a deadlock, and at a statement such as create, alter or drop"
        );
        run("db.execute(\"insert into khipu_rollback values (7)\", [])").unwrap();
        let mut held = db::Connection::open(&db::Config::parse("mysql", &url).unwrap()).unwrap();
        held.begin().unwrap();
        held.run("insert into khipu_rollback values (8)", &[])
            .unwrap();
        assert!(
            held.run("insert into khipu_rollback values (7)", &[])
                .is_err()
        );
        held.run("insert into khipu_rollback values (9)", &[])
            .unwrap();
        assert!(
            held.run("create table khipu_rollback (n int)", &[])
                .is_err()
        );
        assert_eq!(
            held.run("insert into khipu_rollback values (10)", &[])
                .err()
                .unwrap(),
            ENDED
        );
        assert_eq!(held.finish(true).unwrap_err(), ENDED);
        assert!(held.reusable());
        run("assert_eq(db.query(\"select n from khipu_rollback order by n\", []), [{ n: 2 }, { n: 7 }, { n: 8 }, { n: 9 }])").unwrap();
        run("for i in range(200) {\n    assert_eq(db.one(\"select $1 + ${i} as n\", [i]).n, i + i)\n}")
            .unwrap();
        let (open, idle) = db::pool::counts(id);
        assert_eq!(open, idle, "every connection went back to the pool");
        assert!(open <= before.0.max(1), "{open} connections for one caller");
        run("db.execute(\"drop table khipu_rollback\", [])\ndb.close()").unwrap();
        assert_eq!(db::pool::counts(id), (0, 0));
    }
}
