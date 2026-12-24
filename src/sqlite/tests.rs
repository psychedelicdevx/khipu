use crate::db::pool;
use crate::interpreter::Interpreter;
use crate::testing::{error, run, run_in};

fn pass(source: &str) {
    if let Err(error) = run(source) {
        panic!("line {}: {}", error.line, error.message);
    }
}

fn pool_of(interpreter: &mut Interpreter) -> usize {
    crate::testing::run_in(interpreter, "db.pool")
        .unwrap()
        .map(|value| match value {
            crate::interpreter::Value::Number(n) => n as usize,
            other => panic!("a pool should be a number, got {other:?}"),
        })
        .unwrap()
}

fn scratch(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("khipu-{}-{name}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path.to_string_lossy().into_owned()
}

#[test]
fn a_memory_database_connects_and_answers() {
    pass(
        r#"
let db = Sqlite.connect(":memory:")
assert_eq(db.one("select 1 as n", []).n, 1)
assert_eq(db.query("select 1 as n union all select 2", []), [{ n: 1 }, { n: 2 }])
assert_eq(db.execute("create table t (n integer)", []), 0)
assert_eq(db.execute("insert into t values (1), (2), (3)", []), 3)
assert_eq(db.execute("delete from t where n > $1", [1]), 2)
assert_eq(db.execute("select n from t", []), 1)
assert_eq(db.execute("create table u (n integer)", []), 0)
assert_eq(db.execute("pragma user_version = 3", []), 0)
db.execute("insert into u values (1)", [])
assert_eq(db.execute("drop table u", []), 0)
db.execute("create table log (n integer)", [])
db.execute("create trigger logged after insert on t begin insert into log values (new.n); insert into log values (new.n); end", [])
assert_eq(db.execute("insert into t values ($1)", [5]), 1)
assert_eq(db.one("select count(*) as n from log", []).n, 2)
"#,
    );
}

#[test]
fn every_column_type_comes_back_as_a_khipu_value() {
    pass(
        r#"
let db = Sqlite.connect(":memory:")
db.execute("create table kinds (i integer, r real, t text, b blob, flag boolean, small bool, plain integer, absent text)", [])
db.execute("insert into kinds values ($1, $2, $3, $4, $5, $6, $7, $8)", [9007199254740991, 0.1, "héllo", bytes([0, 104, 255]), true, false, true, none])
let row = db.one("select * from kinds", [])
assert_eq(row.i, 9007199254740991)
assert_eq(row.r, 0.1)
assert_eq(row.t, "héllo")
assert_eq(row.b, bytes([0, 104, 255]))
assert_eq(row.flag, true)
assert_eq(row.small, false)
assert_eq(row.plain, 1)
assert_eq(row.absent, none)
assert_eq(db.one("select 2.0 as whole, 2.5 as half, -7 as negative", []), { whole: 2, half: 2.5, negative: -7 })
assert_eq(db.one("select $1 as kept", [-0.5]).kept, -0.5)
"#,
    );
}

#[test]
fn a_list_or_record_parameter_is_stored_as_json_text() {
    pass(
        r#"
let db = Sqlite.connect(":memory:")
let row = db.one("select $1 as list, $2 as record, json_extract($2, '$.lang') as lang", [[1, none, "a"], { lang: "en" }])
assert_eq(row.list, "[1,null,\"a\"]")
assert_eq(row.record, "{\"lang\":\"en\"}")
assert_eq(row.lang, "en")
"#,
    );
}

#[test]
fn dollar_parameters_bind_by_number_wherever_they_appear() {
    pass(
        r#"
let db = Sqlite.connect(":memory:")
assert_eq(db.one("select $2 as b, $1 as a, $2 as again", ["first", "second"]), { b: "second", a: "first", again: "second" })
assert_eq(db.one("select $1 || $1 as twice", ["ab"]).twice, "abab")
assert_eq(db.one("select $3 - $1 as diff, $2 as mid", [1, 2, 10]), { diff: 9, mid: 2 })
assert_eq(db.one("select $1 as quoted", ["it's; drop table x --"]).quoted, "it's; drop table x --")
"#,
    );
}

#[test]
fn the_statement_and_parameters_of_the_postgres_test_run_unchanged() {
    pass(
        r#"
let db = Sqlite.connect(":memory:")
db.execute("create table khipu_kinds (t text, v varchar(10), nm text, i2 int2, i4 int4, i8 int8, f4 float4, f8 float8, num numeric, b boolean, by bytea, ts timestamp, tz timestamptz, d date, u uuid, j json, jb jsonb, ints text, texts text, grid text, absent text)", [])
let added = db.execute("insert into khipu_kinds values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21)", ["héllo", "short", "pg", -7, 2147483647, 9007199254740991, 1.5, 0.1, 12345.678, true, bytes([0, 104, 255]), "2026-12-06 19:22:33.5", "2026-12-06 19:22:33+01", "2026-12-06", "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11", { a: [1, none] }, { lang: "en" }, [1, none, 3], ["a,b", "say \"hi\"", none], [[1, 2], [3, 4]], none])
assert_eq(added, 1)
let row = db.one("select * from khipu_kinds", [])
assert_eq(row.t, "héllo")
assert_eq(row.v, "short")
assert_eq(row.i2, -7)
assert_eq(row.i4, 2147483647)
assert_eq(row.i8, 9007199254740991)
assert_eq(row.f4, 1.5)
assert_eq(row.f8, 0.1)
assert_eq(row.num, 12345.678)
assert_eq(row.b, true)
assert_eq(row.by, bytes([0, 104, 255]))
assert_eq(row.ts, "2026-12-06 19:22:33.5")
assert_eq(row.tz, "2026-12-06 19:22:33+01")
assert_eq(row.d, "2026-12-06")
assert_eq(Json.parse(row.j).a, [1, none])
assert_eq(Json.parse(row.jb).lang, "en")
assert_eq(Json.parse(row.ints), [1, none, 3])
assert_eq(Json.parse(row.texts), ["a,b", "say \"hi\"", none])
assert_eq(Json.parse(row.grid), [[1, 2], [3, 4]])
assert_eq(row.absent, none)
"#,
    );
}

const POSTGRES_STYLE: &str = r#"
fn add_note(db: Database, body: string) -> number {
    return db.execute("insert into notes (body) values ($1)", [body])
}

fn recent(db: Database, count: number) -> list<record> {
    return db.query("select id, body from notes order by id desc limit $1", [count])
}

fn transfer(db: Database, payer: number, payee: number, amount: number) -> any {
    return db.transaction(fn(inside: Database) -> any {
        inside.execute("update accounts set balance = balance - $1 where id = $2", [amount, payer])
        return inside.execute("update accounts set balance = balance + $1 where id = $2", [amount, payee])
    })
}

db.execute("create table notes (id integer primary key, body text)", [])
db.execute("create table accounts (id integer primary key, balance integer check (balance >= 0))", [])
db.execute("insert into accounts values (1, 100), (2, 0)", [])
assert_eq(add_note(db, "it's a note"), 1)
add_note(db, "another")
assert_eq(recent(db, 10), [{ id: 2, body: "another" }, { id: 1, body: "it's a note" }])
assert_eq(transfer(db, 1, 2, 30), 1)
assert_eq(db.query("select balance from accounts order by id", []), [{ balance: 70 }, { balance: 30 }])
"#;

#[test]
fn a_program_written_for_postgres_runs_with_only_the_connect_changed() {
    pass(&format!(
        "let db = Sqlite.connect(\":memory:\")\n{POSTGRES_STYLE}"
    ));
}

#[test]
fn a_failing_statement_rolls_the_transaction_back_and_is_the_error() {
    let mut interpreter = Interpreter::new();
    run_in(
        &mut interpreter,
        &format!("let db = Sqlite.connect(\":memory:\")\n{POSTGRES_STYLE}"),
    )
    .unwrap();
    let id = pool_of(&mut interpreter);
    assert_eq!(pool::counts(id), (1, 1));
    let error = run_in(&mut interpreter, "transfer(db, 1, 2, 500)").unwrap_err();
    assert_eq!(
        error.message,
        "sqlite error: CHECK constraint failed: balance >= 0"
    );
    let failed = run_in(
        &mut interpreter,
        "db.transaction(fn(inside: Database) -> any {\n    inside.execute(\"insert into notes (body) values ($1)\", [\"lost\"])\n    return inside.execute(\"insert into missing values (1)\", [])\n})",
    )
    .unwrap_err();
    assert_eq!(failed.message, "sqlite error: no such table: missing");
    assert_eq!(failed.line, 3);
    assert_eq!(pool::counts(id), (1, 1));
    run_in(
        &mut interpreter,
        "assert_eq(db.query(\"select balance from accounts order by id\", []), [{ balance: 70 }, { balance: 30 }])\nassert_eq(db.one(\"select count(*) as n from notes\", []).n, 2)",
    )
    .unwrap();
}

#[test]
fn a_transaction_whose_body_raises_is_rolled_back_when_its_guard_drops() {
    let mut interpreter = Interpreter::new();
    run_in(
        &mut interpreter,
        "let db = Sqlite.connect(\":memory:\")\ndb.execute(\"create table t (n integer)\", [])",
    )
    .unwrap();
    let id = pool_of(&mut interpreter);
    let error = run_in(
        &mut interpreter,
        "db.transaction(fn(inside: Database) -> any {\n    inside.execute(\"insert into t values ($1)\", [1])\n    assert_eq(1, 2)\n    return none\n})",
    )
    .unwrap_err();
    assert_eq!(error.line, 3);
    assert_eq!(pool::counts(id), (1, 1));
    run_in(
        &mut interpreter,
        "assert_eq(db.one(\"select count(*) as n from t\", []).n, 0)\nassert_eq(db.transaction(fn(inside: Database) -> any { return inside.execute(\"insert into t values ($1)\", [2]) }), 1)\nassert_eq(db.one(\"select n from t\", []).n, 2)",
    )
    .unwrap();
    assert_eq!(
        run_in(
            &mut interpreter,
            "let kept = none\ndb.transaction(fn(inside: Database) -> any {\n    kept = inside\n    return none\n})\nkept.query(\"select 1\", [])"
        )
        .unwrap_err()
        .message,
        "this transaction has already finished"
    );
    assert_eq!(
        run_in(
            &mut interpreter,
            "db.transaction(fn(inside: Database) -> any {\n    return inside.transaction(fn(deeper: Database) -> any { return none })\n})"
        )
        .unwrap_err()
        .message,
        "a transaction cannot start inside another"
    );
    assert_eq!(pool::counts(id), (1, 1));
}

#[test]
fn each_memory_database_is_its_own_and_has_one_connection() {
    pass(
        r#"
let first = Sqlite.connect(":memory:")
let second = Sqlite.connect(":memory:")
first.execute("create table t (n integer)", [])
assert_eq(second.one("select count(*) as n from sqlite_master", []).n, 0)
"#,
    );
    assert_eq!(
        error(
            "let db = Sqlite.connect(\":memory:\")\ndb.transaction(fn(inside: Database) -> any {\n    return db.query(\"select 1\", [])\n})"
        )
        .message,
        "a memory database has one connection and a transaction or another task is using it"
    );
}

#[test]
fn bad_paths_parameters_and_columns_are_errors_in_the_usual_voice() {
    let cases = [
        (
            "Sqlite.connect(\"\")",
            "'path' should be a file path or :memory:, got ''",
        ),
        (
            "Sqlite.connect(\"file:shared?mode=memory\")",
            "'path' should be a file path or :memory:, got 'file:shared?mode=memory'",
        ),
        (
            "Sqlite.connect(\"/khipu-missing-dir/x.db\")",
            "could not open the database at /khipu-missing-dir/x.db: unable to open database file",
        ),
        (
            "Sqlite.connect(\":memory:\").query(\"select $1, $2\", [1, print])",
            "parameter $2 is a function, which cannot be sent to the database",
        ),
        (
            "Sqlite.connect(\":memory:\").query(\"select $1, $2\", [1])",
            "the query has 2 parameters, got 1",
        ),
        (
            "Sqlite.connect(\":memory:\").query(\"select ?\", [1])",
            "the query has no $1; parameters are written $1, $2 and so on",
        ),
        (
            "Sqlite.connect(\":memory:\").query(\"select * from missing\", [])",
            "sqlite error: no such table: missing",
        ),
        (
            "Sqlite.connect(\":memory:\").one(\"select 1 as n where 0\", [])",
            "one expected exactly one row, got 0",
        ),
        (
            "let db = Sqlite.connect(\":memory:\")\ndb.execute(\"create table t (flag boolean)\", [])\ndb.execute(\"insert into t values (2)\", [])\ndb.query(\"select flag from t\", [])",
            "column 'flag' should be a bool, got '2'",
        ),
    ];
    for (source, message) in cases {
        let found = error(source);
        assert_eq!(found.message, message, "for {source}");
    }
    assert_eq!(error("let x = 1\nlet db = Sqlite.connect(\"\")").line, 2);
}

#[test]
fn two_threads_writing_to_one_file_both_finish() {
    let path = scratch("two-writers");
    let writer = |path: String, who: u32| {
        std::thread::spawn(move || {
            let mut interpreter = Interpreter::new();
            run_in(
                &mut interpreter,
                &format!(
                    "let db = Sqlite.connect(\"{path}\")\ndb.execute(\"create table if not exists t (who integer, n integer)\", [])\nfor i in range(100) {{\n    db.transaction(fn(inside: Database) -> any {{\n        inside.execute(\"insert into t values ($1, $2)\", [{who}, i])\n        return inside.execute(\"update t set n = n + 1 where who = $1 and n = $2\", [{who}, i])\n    }})\n    db.execute(\"insert into t values ($1, $2)\", [{who}, -1])\n}}"
                ),
            )
            .map(|_| ())
            .map_err(|error| error.message)
        })
    };
    let first = writer(path.clone(), 1);
    let second = writer(path.clone(), 2);
    first.join().unwrap().unwrap();
    second.join().unwrap().unwrap();
    pass(&format!(
        "let db = Sqlite.connect(\"{path}\")\nassert_eq(db.one(\"select count(*) as n from t\", []).n, 400)\nassert_eq(db.one(\"select count(*) as n from t where who = 2 and n > 0\", []).n, 100)\ndb.close()"
    ));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_file_database_keeps_its_rows_after_close() {
    let path = scratch("reopen");
    pass(&format!(
        "let db = Sqlite.connect(\"{path}\")\ndb.execute(\"create table t (n integer)\", [])\ndb.execute(\"insert into t values ($1)\", [7])\ndb.close()\nassert_eq(db.one(\"select n from t\", []).n, 7)\ndb.close()"
    ));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_memory_database_is_reclaimed_when_nothing_holds_it() {
    let mut interpreter = Interpreter::new();
    run_in(
        &mut interpreter,
        "let db = Sqlite.connect(\":memory:\")\ndb.execute(\"create table t (n integer)\", [])\nfn churn(n: number) {\n    for i in range(n) {\n        assert_eq(Sqlite.connect(\":memory:\").one(\"select $1 as n\", [i]).n, i)\n    }\n}",
    )
    .unwrap();
    let id = pool_of(&mut interpreter);
    run_in(&mut interpreter, "churn(500)").unwrap();
    assert_eq!(pool::counts(id), (1, 1));
    assert!(
        pool::live() < 100,
        "{} pools after 500 connects",
        pool::live()
    );
    let Some(crate::interpreter::Value::Number(gone)) = run_in(
        &mut interpreter,
        "fn scoped() -> number {\n    let held = Sqlite.connect(\":memory:\")\n    held.execute(\"create table t (n integer)\", [])\n    return held.pool\n}\nscoped()",
    )
    .unwrap() else {
        panic!("scoped should give the pool number");
    };
    assert_eq!(
        crate::testing::error(&format!(
            "Database {{ pool: {gone} }}.query(\"select 1\", [])"
        ))
        .message,
        "this database handle was not made by connect"
    );
}

#[test]
fn a_commit_or_rollback_run_inside_a_transaction_is_reported_as_ending_it() {
    let mut interpreter = Interpreter::new();
    run_in(
        &mut interpreter,
        "let db = Sqlite.connect(\":memory:\")\ndb.execute(\"create table t (n integer)\", [])",
    )
    .unwrap();
    let id = pool_of(&mut interpreter);
    for ending in ["commit", "rollback"] {
        let error = run_in(
            &mut interpreter,
            &format!(
                "db.transaction(fn(inside: Database) -> any {{\n    inside.execute(\"insert into t values (1)\", [])\n    return inside.execute(\"{ending}\", [])\n}})"
            ),
        )
        .unwrap_err();
        assert_eq!(
            error.message,
            "the transaction had already ended, by a commit or rollback run inside it"
        );
        assert_eq!(pool::counts(id), (1, 1));
        run_in(
            &mut interpreter,
            "assert_eq(db.one(\"select count(*) as n from t\", []).n, 1)",
        )
        .unwrap();
    }
}

#[test]
fn a_query_names_its_columns_as_they_are_when_it_runs() {
    let path = scratch("columns");
    pass(&format!(
        r#"
let one = Sqlite.connect("{path}")
let two = Sqlite.connect("{path}")
one.query("create table t (a)", [])
one.query("insert into t values (1)", [])
assert_eq(one.query("select * from t", []), [{{ a: 1 }}])
two.query("alter table t add column b bool default 1", [])
assert_eq(one.query("select * from t", []), [{{ a: 1, b: true }}])
two.query("alter table t rename column a to c", [])
assert_eq(one.query(" select * from t; ", []), [{{ c: 1, b: true }}])
let inside = "select name as called, type from pragma_table_info('t')"
assert_eq(one.query(inside, []), [{{ called: "c", type: "" }}, {{ called: "b", type: "bool" }}])
"#
    ));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_table_that_keeps_statements_of_its_own_still_names_its_columns() {
    pass(
        r#"
let db = Sqlite.connect(":memory:")
db.query("create virtual table r using rtree(id, low, high)", [])
db.query("insert into r values (1, 0, 5)", [])
assert_eq(db.query("select * from r", []), [{ id: 1, low: 0, high: 5 }])
assert_eq(db.query("select high from r where low < 3", []), [{ high: 5 }])
"#,
    );
}

#[test]
fn names_in_a_file_that_are_not_text_are_read_like_other_broken_text() {
    let path = scratch("broken");
    super::open(&path)
        .unwrap()
        .execute_batch("create table t (abcd efgh); insert into t values (7)")
        .unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    for name in [b"abcd", b"efgh"] {
        let at = bytes.windows(4).position(|four| four == name).unwrap();
        bytes[at + 2..at + 4].copy_from_slice(b"\xff\xfe");
    }
    std::fs::write(&path, bytes).unwrap();
    pass(&format!(
        r#"
let rows = Sqlite.connect("{path}").query("select * from t", [])
assert_eq("${{rows[0]}}", "{{ab��: 7}}")
"#
    ));
    std::fs::remove_file(path).unwrap();
}

const LOOKED_AT: &str = "
    analysis_limit application_id auto_vacuum automatic_index busy_timeout cache_size
    cache_spill case_sensitive_like cell_size_check checkpoint_fullfsync collation_list
    compile_options count_changes data_version database_list default_cache_size
    defer_foreign_keys empty_result_callbacks encoding foreign_key_check foreign_key_list
    foreign_keys freelist_count full_column_names fullfsync function_list hard_heap_limit
    ignore_check_constraints incremental_vacuum index_info index_list index_xinfo
    integrity_check journal_mode journal_size_limit legacy_alter_table lock_proxy_file
    locking_mode max_page_count mmap_size module_list optimize page_count page_size
    pragma_list query_only quick_check read_uncommitted recursive_triggers
    reverse_unordered_selects schema_version secure_delete short_column_names shrink_memory
    soft_heap_limit synchronous table_info table_list table_xinfo temp_store
    temp_store_directory threads trusted_schema user_version wal_autocheckpoint wal_checkpoint
    writable_schema
";

#[test]
fn every_pragma_was_looked_at_for_ways_out_of_a_list() {
    let connection = super::open(super::MEMORY).unwrap();
    let mut all = connection
        .prepare("select name from pragma_pragma_list")
        .unwrap();
    let names = all.query_map([], |row| row.get::<_, String>(0)).unwrap();
    let new: Vec<String> = names
        .map(Result::unwrap)
        .filter(|name| !LOOKED_AT.split_whitespace().any(|seen| seen == name))
        .collect();
    assert!(
        new.is_empty(),
        "does {new:?} take a path, or reach past its connection? If so, name it in REACHING_OUT"
    );
}

#[test]
fn after_an_error_that_made_sqlite_roll_back_nothing_commits_by_itself() {
    use crate::value::Value;
    let (id, _) = pool::connect("sqlite", ":memory:").unwrap();
    let run = |lease: Value, sql: &str| {
        crate::db::run(&[
            Value::Number(id as f64),
            lease,
            Value::str(sql),
            Value::list(Vec::new()),
            Value::str("rows"),
        ])
        .map(|rows| rows.to_string())
    };
    run(Value::None, "create table t (n integer unique)").unwrap();
    run(Value::None, "insert into t values (1)").unwrap();
    let lease = pool::begin(id).unwrap();
    let inside = || Value::Number(lease as f64);
    run(inside(), "insert into t values (2)").unwrap();
    assert!(run(inside(), "insert or rollback into t values (1)").is_err());
    assert_eq!(
        run(inside(), "insert into t values (3)").unwrap_err(),
        "the transaction had already ended: a commit or rollback ran inside it, or SQLite rolled it back after an error"
    );
    assert!(pool::finish(lease, true).is_err());
    assert_eq!(run(Value::None, "select n from t").unwrap(), "[{n: 1}]");
    pool::release(id);
}
