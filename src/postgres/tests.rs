use std::io::{Cursor, Read, Write};
use std::sync::{Arc, Mutex};

use super::connection::{Config, Connection, affected};
use super::messages::{self, Backend};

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

fn local() -> Config {
    Config::parse("postgres://ada:secret@localhost/app?sslmode=disable").unwrap()
}

fn scripted(replies: &[Vec<u8>]) -> (Result<Connection, String>, Arc<Mutex<Vec<u8>>>) {
    let output = Arc::new(Mutex::new(Vec::new()));
    let script = Script {
        input: Cursor::new(replies.concat()),
        output: output.clone(),
    };
    (Connection::over(Box::new(script), &local()), output)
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
        authentication(0, &[]),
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
    assert!(sent.ends_with(&messages::extended("select 1", &[])));
}

#[test]
fn a_server_error_is_reported_and_the_connection_stays_usable() {
    let (connection, _) = scripted(&[
        authentication(0, &[]),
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
    let (connection, _) = scripted(&[authentication(0, &[]), ready()]);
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
    let outcome = connection.run("select 1 as one", &[]).unwrap();
    assert_eq!(outcome.columns[0].name, "one");
    assert_eq!(outcome.rows, [[Some(b"1".to_vec())]]);
    connection.close();
}
