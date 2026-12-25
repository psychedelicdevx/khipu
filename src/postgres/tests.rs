use std::io::{Cursor, Read, Write};
use std::sync::{Arc, Mutex};

use super::connection::Outcome;
use super::connection::{Config, Connection, affected, scram};
use super::messages::{self, Backend, Column};
use super::types;
use crate::db;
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

fn message(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend((body.len() as u32 + 4).to_be_bytes());
    out.extend(body);
    out
}

fn ready() -> Vec<u8> {
    message(b'Z', b"I")
}

fn authentication(code: u32, data: &[u8]) -> Vec<u8> {
    let mut body = code.to_be_bytes().to_vec();
    body.extend(data);
    message(b'R', &body)
}

fn row_description(columns: &[(&str, u32)]) -> Vec<u8> {
    let mut body = (columns.len() as u16).to_be_bytes().to_vec();
    for (name, oid) in columns {
        body.extend(name.as_bytes());
        body.push(0);
        body.extend([0u8; 6]);
        body.extend(oid.to_be_bytes());
        body.extend([0u8; 8]);
    }
    message(b'T', &body)
}

fn data_row(values: &[Option<&str>]) -> Vec<u8> {
    let mut body = (values.len() as u16).to_be_bytes().to_vec();
    for value in values {
        match value {
            Some(text) => {
                body.extend((text.len() as u32).to_be_bytes());
                body.extend(text.as_bytes());
            }
            None => body.extend((-1i32).to_be_bytes()),
        }
    }
    message(b'D', &body)
}

fn error_response(code: &str, text: &str) -> Vec<u8> {
    let body = format!("SERROR\0C{code}\0M{text}\0\0");
    message(b'E', body.as_bytes())
}

fn pg(url: &str) -> db::Config {
    db::Config::Postgres(Config::parse(url).unwrap())
}

fn local() -> Config {
    Config::parse("postgres://ada:secret@localhost/app?sslmode=disable").unwrap()
}

fn scripted(replies: &[Vec<u8>]) -> (Result<Connection, String>, Arc<Mutex<Vec<u8>>>) {
    let output = Arc::new(Mutex::new(Vec::new()));
    let script = Script {
        input: Cursor::new(replies.concat()),
        output: output.clone(),
    };
    (Connection::over(Box::new(script), &local(), "abc"), output)
}

fn signed_in() -> Vec<u8> {
    let server_first = "r=abcdef,s=c2FsdA==,i=16";
    let (_, signature) = scram("secret", "n=,r=abc", server_first).unwrap();
    [
        authentication(10, b"SCRAM-SHA-256\0\0"),
        authentication(11, server_first.as_bytes()),
        authentication(
            12,
            format!("v={}", crate::encoding::base64(&signature)).as_bytes(),
        ),
        authentication(0, &[]),
    ]
    .concat()
}

#[test]
fn the_startup_message_names_the_user_database_and_protocol_version() {
    let bytes = messages::startup("ada", "app");
    assert_eq!(&bytes[..4], &(bytes.len() as u32).to_be_bytes());
    assert_eq!(&bytes[4..8], &[0, 3, 0, 0]);
    let text = String::from_utf8_lossy(&bytes[8..]);
    assert_eq!(
        text,
        "user\0ada\0database\0app\0client_encoding\0UTF8\0DateStyle\0ISO\0\0"
    );
}

#[test]
fn a_query_is_parse_bind_describe_execute_sync_with_text_parameters() {
    let bytes = messages::extended("select $1, $2", &[Some("7".to_string()), None]);
    let mut kinds = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        kinds.push(bytes[at] as char);
        let len = u32::from_be_bytes(bytes[at + 1..at + 5].try_into().unwrap()) as usize;
        at += 1 + len;
    }
    assert_eq!(kinds, ['P', 'B', 'D', 'E', 'S']);
    let parse_len = u32::from_be_bytes(bytes[1..5].try_into().unwrap()) as usize;
    assert_eq!(&bytes[5..1 + parse_len], b"\0select $1, $2\0\0\0");
    let bind = &bytes[1 + parse_len..];
    let bind_len = u32::from_be_bytes(bind[1..5].try_into().unwrap()) as usize;
    assert_eq!(
        &bind[5..1 + bind_len],
        &[0, 0, 0, 0, 0, 2, 0, 0, 0, 1, b'7', 255, 255, 255, 255, 0, 0]
    );
}

#[test]
fn backend_messages_decode_rows_columns_and_errors() {
    let stream = [
        row_description(&[("id", 23), ("name", 25)]),
        data_row(&[Some("1"), None]),
        message(b'C', b"SELECT 1\0"),
        error_response("42P01", "relation \"nope\" does not exist"),
    ]
    .concat();
    let mut input = Cursor::new(stream);
    let Backend::RowDescription(columns) = messages::read(&mut input).unwrap() else {
        panic!("expected a row description");
    };
    assert_eq!(
        columns
            .iter()
            .map(|c| (c.name.as_str(), c.oid))
            .collect::<Vec<_>>(),
        [("id", 23), ("name", 25)]
    );
    let Backend::DataRow(row) = messages::read(&mut input).unwrap() else {
        panic!("expected a data row");
    };
    assert_eq!(row, [Some(b"1".to_vec()), None]);
    let Backend::CommandComplete(tag) = messages::read(&mut input).unwrap() else {
        panic!("expected a command tag");
    };
    assert_eq!(tag, "SELECT 1");
    let Backend::Error(text) = messages::read(&mut input).unwrap() else {
        panic!("expected an error");
    };
    assert_eq!(
        text,
        "postgres error 42P01: relation \"nope\" does not exist"
    );
}

#[test]
fn a_truncated_or_oversized_message_is_an_error() {
    let mut short = Cursor::new(message(b'D', &[0, 1, 0, 0, 0, 9, b'x']));
    assert_eq!(
        messages::read(&mut short).err().unwrap().to_string(),
        "the server sent a malformed 'D' message"
    );
    let mut huge = Cursor::new(vec![b'D', 0x7f, 0xff, 0xff, 0xff]);
    assert_eq!(
        messages::read(&mut huge).err().unwrap().to_string(),
        "the server sent a message of 2147483647 bytes"
    );
}

#[test]
fn a_connection_starts_up_and_runs_a_query_through_the_extended_protocol() {
    let (connection, output) = scripted(&[
        signed_in(),
        message(b'S', b"server_version\x0018\0"),
        message(b'K', &[0, 0, 0, 1, 0, 0, 0, 2]),
        ready(),
        message(b'1', &[]),
        message(b'2', &[]),
        row_description(&[("?column?", 23)]),
        data_row(&[Some("1")]),
        message(b'C', b"SELECT 1\0"),
        ready(),
    ]);
    let mut connection = connection.unwrap();
    let outcome = connection.run("select 1", &[]).unwrap();
    assert_eq!(outcome.columns[0].name, "?column?");
    assert_eq!(outcome.rows, [[Some(b"1".to_vec())]]);
    assert_eq!(affected(&outcome.tag), 1.0);
    let sent = output.lock().unwrap();
    assert!(sent.starts_with(&messages::startup("ada", "app")));
    let text = String::from_utf8_lossy(&sent);
    assert!(text.contains("n,,n=,r=abc"));
    assert!(text.contains("c=biws,r=abcdef,p="));
    assert!(sent.ends_with(&messages::extended("select 1", &[])));
}

#[test]
fn a_server_error_is_reported_and_the_connection_stays_usable() {
    let (connection, _) = scripted(&[
        signed_in(),
        ready(),
        error_response("42601", "syntax error at or near \"selec\""),
        ready(),
    ]);
    let mut connection = connection.unwrap();
    assert_eq!(
        connection.run("selec 1", &[]).err().unwrap(),
        "postgres error 42601: syntax error at or near \"selec\""
    );
    assert!(!connection.broken);
}

#[test]
fn a_closed_socket_marks_the_connection_broken() {
    let (connection, _) = scripted(&[signed_in(), ready()]);
    let mut connection = connection.unwrap();
    assert_eq!(
        connection.run("select 1", &[]).err().unwrap(),
        "lost the connection to the database: failed to fill whole buffer"
    );
    assert!(connection.broken);
}

#[test]
fn an_error_during_startup_is_reported() {
    let (connection, _) = scripted(&[error_response("3D000", "database \"app\" does not exist")]);
    assert_eq!(
        connection.err().unwrap(),
        "postgres error 3D000: database \"app\" does not exist"
    );
}

#[test]
fn rows_affected_come_from_the_command_tag() {
    assert_eq!(affected("INSERT 0 3"), 3.0);
    assert_eq!(affected("UPDATE 2"), 2.0);
    assert_eq!(affected("CREATE TABLE"), 0.0);
}

#[test]
fn a_url_gives_host_port_user_password_database_and_tls() {
    assert_eq!(
        Config::parse("postgres://ada:p%40ss+word@db.example.com:6543/shop").unwrap(),
        Config {
            host: "db.example.com".to_string(),
            port: 6543,
            user: "ada".to_string(),
            password: "p@ss+word".to_string(),
            database: "shop".to_string(),
            tls: true,
            root: None,
        }
    );
    let local =
        Config::parse("postgresql://ada@[::1]?sslmode=require&sslrootcert=/etc/ssl/root.crt")
            .unwrap();
    assert_eq!(
        (local.host.as_str(), local.port, local.database.as_str()),
        ("::1", 5432, "ada")
    );
    assert_eq!(local.root.as_deref(), Some("/etc/ssl/root.crt"));
    assert!(!local.password.contains(':'));
    assert!(
        !Config::parse("postgres://ada@h?sslmode=disable")
            .unwrap()
            .tls
    );
}

#[test]
fn a_bad_url_is_an_error_that_does_not_show_the_password() {
    let cases = [
        (
            "mysql://ada:secret@h/db",
            "a database URL should start with postgres://, got 'mysql'",
        ),
        (
            "ada:secret@h/db",
            "the database URL has no scheme; it should start with postgres://",
        ),
        ("postgres://h/db", "the database URL has no user name"),
        (
            "postgres://:secret@h/db",
            "the database URL has no user name",
        ),
        ("postgres://ada:secret@/db", "the database URL has no host"),
        (
            "postgres://ada:secret@h:99999/db",
            "'port' should be a number from 1 to 65535, got '99999'",
        ),
        (
            "postgres://ada:secret@h/db?sslmode=prefer",
            "'sslmode' should be disable or require, got 'prefer'",
        ),
        (
            "postgres://ada:secret@h/db?pool=4",
            "the database URL has a parameter 'pool' that khipu does not know; it knows sslmode and sslrootcert",
        ),
    ];
    for (url, expected) in cases {
        let error = Config::parse(url).unwrap_err();
        assert_eq!(error, expected, "for {url}");
        assert!(!error.contains("secret"));
    }
}

#[test]
fn select_one_against_a_real_server() {
    let Ok(url) = std::env::var("KHIPU_POSTGRES_URL") else {
        println!("skipped: set KHIPU_POSTGRES_URL to run against a real Postgres");
        return;
    };
    let mut connection = Connection::open(&Config::parse(&url).unwrap()).unwrap();
    let outcome = connection
        .run(
            "select 1 as one, ssl from pg_stat_ssl where pid = pg_backend_pid()",
            &[],
        )
        .unwrap();
    assert_eq!(outcome.columns[0].name, "one");
    assert_eq!(outcome.rows[0][0], Some(b"1".to_vec()));
    let tls = !url.contains("sslmode=disable");
    assert_eq!(
        outcome.rows[0][1],
        Some(if tls { b"t" } else { b"f" }.to_vec())
    );
    connection.close();
}

#[test]
fn scram_matches_the_rfc_7677_exchange() {
    let first = "n=user,r=rOprNGfwEbeRWgbNEkqO";
    let server_first =
        "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";
    let (last, signature) = scram("pencil", first, server_first).unwrap();
    assert_eq!(
        last,
        "c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
    );
    assert_eq!(
        crate::encoding::base64(&signature),
        "6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4="
    );
}

#[test]
fn scram_refuses_a_nonce_it_did_not_start_or_a_malformed_message() {
    assert_eq!(
        scram("pencil", "n=,r=abc", "r=xyz123,s=AAAA,i=4096").unwrap_err(),
        "the server's SCRAM nonce does not extend ours"
    );
    assert_eq!(
        scram("pencil", "n=,r=abc", "r=abc123,s=AAAA,i=0").unwrap_err(),
        "the server sent a malformed SCRAM message 'r=abc123,s=AAAA,i=0'"
    );
    assert_eq!(
        scram("pencil", "n=,r=abc", "r=abc123,i=4096").unwrap_err(),
        "the server sent a malformed SCRAM message 'r=abc123,i=4096'"
    );
}

#[test]
fn only_scram_sha_256_is_accepted_to_sign_in() {
    let cases = [
        (
            authentication(0, &[]),
            "the server let khipu in without a password; khipu signs in only with SCRAM-SHA-256",
        ),
        (
            authentication(3, &[]),
            "the server asked for the password in clear text; khipu signs in only with SCRAM-SHA-256",
        ),
        (
            authentication(5, &[1, 2, 3, 4]),
            "the server asked for an MD5 password; set password_encryption to scram-sha-256 and set the password again, since khipu signs in only with SCRAM-SHA-256",
        ),
        (
            authentication(7, &[]),
            "the server asked for authentication method 7, but khipu signs in only with SCRAM-SHA-256",
        ),
        (
            authentication(10, b"SCRAM-SHA-1\0\0"),
            "the server offered SCRAM-SHA-1, but khipu signs in only with SCRAM-SHA-256",
        ),
        (
            error_response("28P01", "password authentication failed for user \"ada\""),
            "postgres error 28P01: password authentication failed for user \"ada\"",
        ),
    ];
    for (reply, expected) in cases {
        assert_eq!(scripted(&[reply]).0.err().unwrap(), expected);
    }
}

#[test]
fn a_server_that_does_not_extend_the_nonce_is_refused() {
    let (connection, output) = scripted(&[
        authentication(10, b"SCRAM-SHA-256-PLUS\0SCRAM-SHA-256\0\0"),
        authentication(11, b"r=someone-else,s=AAAA,i=4096"),
    ]);
    assert_eq!(
        connection.err().unwrap(),
        "the server's SCRAM nonce does not extend ours"
    );
    let sent = output.lock().unwrap();
    let text = String::from_utf8_lossy(&sent);
    assert!(text.contains("SCRAM-SHA-256\0"));
    assert!(text.contains("n,,n=,r="));
}

#[test]
fn a_server_signature_that_does_not_match_is_refused() {
    let (connection, _) = scripted(&[
        authentication(10, b"SCRAM-SHA-256\0\0"),
        authentication(11, b"r=abcdef,s=c2FsdA==,i=16"),
        authentication(12, b"v=AAAA"),
    ]);
    assert_eq!(
        connection.err().unwrap(),
        "the server's SCRAM signature does not match, so it may not be the server it claims to be"
    );
}

#[test]
fn a_server_that_will_not_speak_tls_is_refused_with_the_way_out() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = [0u8; 8];
        socket.read_exact(&mut request).unwrap();
        assert_eq!(request, messages::SSL_REQUEST);
        socket.write_all(b"N").unwrap();
    });
    let config = Config::parse(&format!("postgres://ada:secret@127.0.0.1:{port}/app")).unwrap();
    assert_eq!(
        Connection::open(&config).err().unwrap(),
        format!(
            "the database at 127.0.0.1:{port}/app does not accept TLS; add sslmode=disable to the URL to connect without it"
        )
    );
}

#[test]
fn a_tls_handshake_that_fails_is_named_in_the_error() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = [0u8; 8];
        socket.read_exact(&mut request).unwrap();
        socket
            .write_all(b"SHTTP/1.1 400 Bad Request\r\n\r\n")
            .unwrap();
    });
    let config = Config::parse(&format!("postgres://ada:secret@localhost:{port}/app")).unwrap();
    let error = Connection::open(&config).err().unwrap();
    assert!(
        error.starts_with(&format!(
            "cannot start TLS with the database at localhost:{port}/app: "
        )),
        "{error}"
    );
}

#[test]
fn an_unreachable_server_is_named_in_the_error() {
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let config = Config::parse(&format!(
        "postgres://ada:secret@127.0.0.1:{port}/app?sslmode=disable"
    ))
    .unwrap();
    let error = Connection::open(&config).err().unwrap();
    assert!(
        error.starts_with(&format!(
            "cannot reach the database at 127.0.0.1:{port}/app: "
        )),
        "{error}"
    );
}

fn outcome(columns: &[(&str, u32)], rows: &[&[Option<&str>]]) -> Outcome {
    Outcome {
        columns: columns
            .iter()
            .map(|(name, oid)| Column {
                name: (*name).to_string(),
                oid: *oid,
            })
            .collect(),
        rows: rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|v| v.map(|t| t.as_bytes().to_vec()))
                    .collect()
            })
            .collect(),
        tag: String::new(),
    }
}

fn read_one(oid: u32, text: &str) -> Result<String, String> {
    let rows = types::rows(&outcome(&[("c", oid)], &[&[Some(text)]]))?;
    let Value::Record(record) = &rows[0] else {
        panic!("a row should be a record");
    };
    let value = record.borrow().iter().next().unwrap().1.clone();
    Ok(format!("{} {value}", value.type_name()))
}

#[test]
fn column_types_map_to_khipu_values() {
    let cases = [
        (25, "hello", "string hello"),
        (1043, "short", "string short"),
        (19, "pg_class", "string pg_class"),
        (1042, "ab  ", "string ab  "),
        (23, "42", "number 42"),
        (21, "-7", "number -7"),
        (20, "9007199254740993", "number 9007199254740992"),
        (700, "1.5", "number 1.5"),
        (701, "Infinity", "number inf"),
        (1700, "12345.678", "number 12345.678"),
        (1700, "NaN", "number NaN"),
        (16, "t", "bool true"),
        (16, "f", "bool false"),
        (17, "\\x6869", "bytes <2 bytes>"),
        (
            1114,
            "2026-12-06 19:22:33.186",
            "string 2026-12-06 19:22:33.186",
        ),
        (
            1184,
            "2026-12-06 19:22:33+01",
            "string 2026-12-06 19:22:33+01",
        ),
        (1082, "2026-12-06", "string 2026-12-06"),
        (
            2950,
            "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
            "string a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
        ),
        (3802, "{\"a\": [1, null]}", "record {a: [1, none]}"),
        (114, "[true]", "list [true]"),
        (1007, "{1,2,NULL}", "list [1, 2, none]"),
        (
            1009,
            "{a,\"b c\",\"d\\\"e\",NULL}",
            "list [\"a\", \"b c\", \"d\\\"e\", none]",
        ),
        (1007, "{{1,2},{3,4}}", "list [[1, 2], [3, 4]]"),
        (1000, "{}", "list []"),
        (1001, "{\"\\\\x00ff\"}", "list [<2 bytes>]"),
        (3807, "{\"{\\\"a\\\": 1}\"}", "list [{a: 1}]"),
    ];
    for (oid, text, expected) in cases {
        assert_eq!(
            read_one(oid, text).unwrap(),
            expected,
            "oid {oid} text {text}"
        );
    }
}

#[test]
fn a_row_is_a_record_keyed_by_column_name_and_null_is_none() {
    let rows = types::rows(&outcome(
        &[("id", 23), ("name", 25)],
        &[&[Some("1"), Some("Ada")], &[Some("2"), None]],
    ))
    .unwrap();
    let shown: Vec<String> = rows.iter().map(ToString::to_string).collect();
    assert_eq!(shown, ["{id: 1, name: \"Ada\"}", "{id: 2, name: none}"]);
}

#[test]
fn an_unknown_type_or_unreadable_text_is_an_error_naming_the_column() {
    assert_eq!(
        types::rows(&outcome(&[("starts", 1083)], &[])).unwrap_err(),
        "column 'starts' has type OID 1083, which khipu does not read; cast it to text in the query, as in starts::text"
    );
    assert_eq!(
        read_one(23, "lots").unwrap_err(),
        "column 'c' should be a number, got 'lots'"
    );
    assert_eq!(
        read_one(16, "maybe").unwrap_err(),
        "column 'c' should be a bool, got 'maybe'"
    );
    assert_eq!(
        read_one(17, "\\x6").unwrap_err(),
        "column 'c' should be bytea, got '\\x6'"
    );
    assert_eq!(
        read_one(3802, "{").unwrap_err(),
        "column 'c' should be JSON, got '{'"
    );
    assert_eq!(
        read_one(1007, "{1,2").unwrap_err(),
        "column 'c' should be an array, got '{1,2'"
    );
}

#[test]
fn parameters_are_sent_as_text_the_server_parses() {
    let record = Value::record(vec![(std::rc::Rc::from("a"), Value::Number(1.0))]);
    let values = [
        Value::None,
        Value::Number(42.0),
        Value::Number(0.5),
        Value::Number(f64::NAN),
        Value::Number(f64::NEG_INFINITY),
        Value::Bool(true),
        Value::str("it's \"quoted\""),
        Value::Bytes(std::rc::Rc::new(vec![0, 255])),
        Value::list(vec![
            Value::Number(1.0),
            Value::None,
            Value::str("a,b"),
            Value::list(vec![Value::Bool(false)]),
        ]),
        record.clone(),
        Value::list(vec![record]),
    ];
    let sent = types::params(&values).unwrap();
    let expected = [
        None,
        Some("42"),
        Some("0.5"),
        Some("NaN"),
        Some("-Infinity"),
        Some("true"),
        Some("it's \"quoted\""),
        Some("\\x00ff"),
        Some("{1,NULL,\"a,b\",{false}}"),
        Some("{\"a\":1}"),
        Some("{\"{\\\"a\\\":1}\"}"),
    ];
    assert_eq!(sent, expected.map(|v| v.map(ToString::to_string)).to_vec());
}

#[test]
fn a_value_that_has_no_database_form_is_an_error_naming_the_parameter() {
    let function = Value::Native(&crate::value::NATIVES[0]);
    assert_eq!(
        types::params(&[Value::None, function]).unwrap_err(),
        "parameter $2 is a function, which cannot be sent to the database"
    );
}

#[test]
fn an_array_nested_deeper_than_postgres_allows_is_refused() {
    let deep = format!("{}1{}", "{".repeat(8), "}".repeat(8));
    assert_eq!(
        read_one(1007, &deep).unwrap_err(),
        format!("column 'c' should be an array, got '{deep}'")
    );
    assert_eq!(
        read_one(1007, "{{{{{{1}}}}}}").unwrap(),
        "list [[[[[[1]]]]]]"
    );
}

#[test]
fn a_list_parameter_that_contains_itself_is_refused() {
    let list = Value::list(Vec::new());
    if let Value::List(items) = &list {
        items.borrow_mut().push(list.clone());
    }
    assert_eq!(
        types::params(std::slice::from_ref(&list)).unwrap_err(),
        "parameter $1 is a list nested too deeply, which cannot be sent to the database"
    );
    if let Value::List(items) = &list {
        items.borrow_mut().pop();
    }
}

#[test]
fn one_wants_exactly_one_row_and_execute_counts_rows() {
    let one = Value::str("one");
    let none = outcome(&[("n", 23)], &[]);
    assert_eq!(
        db::shape(db::Outcome::Postgres(none), &one).unwrap_err(),
        "one expected exactly one row, got 0"
    );
    let two = outcome(&[("n", 23)], &[&[Some("1")], &[Some("2")]]);
    assert_eq!(
        db::shape(db::Outcome::Postgres(two), &one).unwrap_err(),
        "one expected exactly one row, got 2"
    );
    let single = outcome(&[("n", 23)], &[&[Some("1")]]);
    assert_eq!(
        db::shape(db::Outcome::Postgres(single), &one)
            .unwrap()
            .to_string(),
        "{n: 1}"
    );
    let mut deleted = outcome(&[], &[]);
    deleted.tag = "DELETE 4".to_string();
    assert_eq!(
        db::shape(db::Outcome::Postgres(deleted), &Value::str("count"))
            .unwrap()
            .to_string(),
        "4"
    );
}

#[test]
fn the_module_reports_bad_urls_handles_and_parameters_at_the_line_of_the_call() {
    let bad =
        crate::testing::error("let x = 1\nlet db = Postgres.connect(\"mysql://ada:secret@h/db\")");
    assert_eq!(bad.line, 2);
    assert_eq!(
        bad.message,
        "a database URL should start with postgres://, got 'mysql'"
    );
    assert_eq!(
        crate::testing::error("Database { pool: 999999999 }.query(\"select 1\", [])").message,
        "this database handle was not made by connect"
    );
    assert_eq!(
        crate::testing::error("Database { pool: 999999999 }.close()").message,
        "this database handle was not made by connect"
    );
    let rows = Value::str("rows");
    let select = Value::str("select 1");
    assert_eq!(
        db::run(&[
            Value::str("x"),
            Value::None,
            select.clone(),
            Value::list(Vec::new()),
            rows.clone()
        ])
        .unwrap_err(),
        "a database handle should be a number, got string"
    );
    assert_eq!(
        db::run(&[
            Value::Number(999999999.0),
            Value::None,
            select,
            Value::str("oops"),
            rows
        ])
        .unwrap_err(),
        "'params' should be a list, got string"
    );
    let (connection, _) = scripted(&[signed_in(), ready()]);
    let (id, lease) = db::pool::lease(
        pg("postgres://ada:secret@localhost/app"),
        db::Connection::Postgres(connection.unwrap()),
    );
    assert_eq!(
        crate::testing::error(&format!(
            "Database {{ pool: {id}, lease: {lease} }}.query(\"select $1\", [print])"
        ))
        .message,
        "parameter $1 is a function, which cannot be sent to the database"
    );
}

const ROUND_TRIP: &str = r#"
let row = db.transaction(fn(inside: Database) -> any {
    inside.execute("set local timezone to 'UTC'", [])
    inside.execute("create temporary table khipu_kinds (t text, v varchar(10), nm name, i2 int2, i4 int4, i8 int8, f4 float4, f8 float8, num numeric, b bool, by bytea, ts timestamp, tz timestamptz, d date, u uuid, j json, jb jsonb, ints int4[], texts text[], grid int8[][], nothing text) on commit drop", [])
    let added = inside.execute("insert into khipu_kinds values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21)", ["héllo", "short", "pg", -7, 2147483647, 9007199254740991, 1.5, 0.1, 12345.678, true, bytes([0, 104, 255]), "2026-12-06 19:22:33.5", "2026-12-06 19:22:33+01", "2026-12-06", "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11", { a: [1, none] }, { lang: "en" }, [1, none, 3], ["a,b", "say \"hi\"", none], [[1, 2], [3, 4]], none])
    assert_eq(added, 1)
    return inside.one("select * from khipu_kinds", [])
})
assert_eq(row.t, "héllo")
assert_eq(row.v, "short")
assert_eq(row.nm, "pg")
assert_eq(row.i2, -7)
assert_eq(row.i4, 2147483647)
assert_eq(row.i8, 9007199254740991)
assert_eq(row.f4, 1.5)
assert_eq(row.f8, 0.1)
assert_eq(row.num, 12345.678)
assert_eq(row.b, true)
assert_eq(row.by, bytes([0, 104, 255]))
assert_eq(row.ts, "2026-12-06 19:22:33.5")
assert_eq(row.tz, "2026-12-06 18:22:33+00")
assert_eq(row.d, "2026-12-06")
assert_eq(row.u, "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11")
assert_eq(row.j.a, [1, none])
assert_eq(row.jb.lang, "en")
assert_eq(row.ints, [1, none, 3])
assert_eq(row.texts, ["a,b", "say \"hi\"", none])
assert_eq(row.grid, [[1, 2], [3, 4]])
assert_eq(row.nothing, none)
assert_eq(db.one("select $1::text as echoed", ["it's; drop table x --"]).echoed, "it's; drop table x --")
"#;

#[test]
fn a_real_server_round_trips_every_type_rolls_back_and_returns_connections() {
    let Ok(url) = std::env::var("KHIPU_POSTGRES_URL") else {
        println!("skipped: set KHIPU_POSTGRES_URL to run against a real Postgres");
        return;
    };
    let mut interpreter = crate::interpreter::Interpreter::new();
    let mut run = |source: &str| crate::testing::run_in(&mut interpreter, source);
    run(&format!(
        "let db = Postgres.connect(\"{url}\")\ndb.execute(\"create table if not exists khipu_rollback (n int)\", [])\ndb.execute(\"truncate khipu_rollback\", [])"
    ))
    .unwrap();
    run(ROUND_TRIP).unwrap();

    let id = db::pool::connect("postgres", &url).unwrap().0;
    let before = db::pool::counts(id);
    let error = run("db.transaction(fn(inside: Database) -> any {\n    inside.execute(\"insert into khipu_rollback values ($1)\", [1])\n    return inside.execute(\"insert into khipu_missing values (1)\", [])\n})")
        .unwrap_err();
    assert_eq!(
        error.message,
        "postgres error 42P01: relation \"khipu_missing\" does not exist"
    );
    assert_eq!(error.line, 3);
    assert_eq!(db::pool::counts(id), before);
    run("db.transaction(fn(inside: Database) -> any {\n    return inside.execute(\"insert into khipu_rollback values ($1)\", [2])\n})").unwrap();
    let Some(Value::List(rows)) = run("db.query(\"select n from khipu_rollback\", [])").unwrap()
    else {
        panic!("query should give a list");
    };
    assert_eq!(rows.borrow().len(), 1);

    run("for i in range(200) {\n    assert_eq(db.one(\"select $1::int as n\", [i]).n, i)\n}")
        .unwrap();
    let (open, idle) = db::pool::counts(id);
    assert_eq!(open, idle, "every connection went back to the pool");
    assert!(open <= before.0.max(1), "{open} connections for one caller");
    assert_eq!(
        run("let kept = none\ndb.transaction(fn(inside: Database) -> any {\n    kept = inside\n    return none\n})\nkept.query(\"select 1\", [])").unwrap_err().message,
        "this transaction has already finished"
    );
    assert_eq!(
        run("db.transaction(fn(inside: Database) -> any {\n    return inside.transaction(fn(deeper: Database) -> any { return none })\n})").unwrap_err().message,
        "a transaction cannot start inside another"
    );
    assert_eq!(db::pool::counts(id).0, db::pool::counts(id).1);
    assert_eq!(
        run("db.execute(\"copy khipu_rollback from stdin\", [])")
            .unwrap_err()
            .message,
        "postgres error 57014: COPY from stdin failed: khipu sends no rows to a copy statement"
    );
    run("db.execute(\"drop table khipu_rollback\", [])\ndb.close()").unwrap();
    assert_eq!(db::pool::counts(id), (0, 0));
}

#[test]
fn a_full_pool_and_a_finished_or_busy_transaction_are_errors() {
    use crate::db::pool;
    let (id, busy) = pool::full(pg("postgres://ada:secret@nowhere.invalid/app"));
    assert_eq!(
        pool::take(id).err().unwrap(),
        format!(
            "the pool for nowhere.invalid:5432/app already has {} connections open and all are in use",
            pool::CAP
        )
    );
    assert_eq!(
        pool::leased(busy, |_| ()).unwrap_err(),
        "this transaction is in use by another task"
    );
    assert_eq!(
        pool::finish(busy, true).unwrap_err(),
        "this transaction is in use by another task"
    );
    assert_eq!(pool::counts(id), (pool::CAP - 1, 0));
    assert_eq!(
        pool::leased(busy, |_| ()).unwrap_err(),
        "this transaction has already finished"
    );
    assert_eq!(
        pool::finish(busy, true).unwrap_err(),
        "this transaction has already finished"
    );
    use crate::task::Endpoint;
    assert_eq!(
        pool::Guard(busy).send(&Value::None).unwrap_err(),
        "a transaction cannot be sent values"
    );
    let nested = db::begin(&[Value::Number(id as f64), Value::Number(busy as f64)]);
    assert_eq!(
        nested.unwrap_err(),
        "a transaction cannot start inside another"
    );
}

#[test]
fn committing_a_transaction_the_server_rolled_back_is_an_error() {
    let (connection, _) = scripted(&[
        signed_in(),
        ready(),
        message(b'C', b"BEGIN\0"),
        message(b'Z', b"T"),
        message(b'C', b"ROLLBACK\0"),
        message(b'Z', b"I"),
    ]);
    let mut connection = connection.unwrap();
    connection.run("begin", &[]).unwrap();
    let (id, lease) = db::pool::lease(
        pg("postgres://ada:secret@localhost/app"),
        db::Connection::Postgres(connection),
    );
    assert_eq!(
        db::pool::finish(lease, true).unwrap_err(),
        "the transaction was rolled back because a statement in it failed"
    );
    assert_eq!(db::pool::counts(id), (1, 1));
}

#[test]
fn a_fatal_error_before_the_server_hangs_up_is_the_error_reported() {
    let (connection, _) = scripted(&[
        signed_in(),
        ready(),
        error_response(
            "57P01",
            "terminating connection due to administrator command",
        ),
    ]);
    let mut connection = connection.unwrap();
    assert_eq!(
        connection.run("select 1", &[]).err().unwrap(),
        "postgres error 57P01: terminating connection due to administrator command"
    );
    assert!(connection.broken);
}

#[test]
fn a_server_that_strays_from_the_sign_in_steps_is_refused() {
    assert_eq!(
        scripted(&[ready()]).0.err().unwrap(),
        "the server did not start authentication"
    );
    assert_eq!(
        scripted(&[authentication(10, b"SCRAM-SHA-256\0\0"), ready()])
            .0
            .err()
            .unwrap(),
        "the server broke off the SCRAM exchange"
    );
    let mut stray = signed_in();
    stray.truncate(stray.len() - authentication(0, &[]).len());
    assert_eq!(
        scripted(&[stray, ready()]).0.err().unwrap(),
        "the server did not finish authentication"
    );
}
