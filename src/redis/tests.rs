use std::io::{Cursor, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use std::sync::atomic::{AtomicBool, Ordering};

use super::{
    Config, Connection, Reply, Subscription, encode, failed, read, record, subscribe, value,
};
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

fn scripted(url: &str, replies: &[u8]) -> (Result<Connection, String>, Arc<Mutex<Vec<u8>>>) {
    let output = Arc::new(Mutex::new(Vec::new()));
    let script = Script {
        input: Cursor::new(replies.to_vec()),
        output: output.clone(),
    };
    let config = Config::parse(url).unwrap();
    (Connection::over(Box::new(script), None, &config), output)
}

fn words(args: &[&str]) -> Vec<Vec<u8>> {
    args.iter().map(|arg| arg.as_bytes().to_vec()).collect()
}

fn parse(bytes: &[u8]) -> std::io::Result<Reply> {
    read(&mut Cursor::new(bytes.to_vec()), 0)
}

fn serve(script: &'static [&'static [u8]]) -> (u16, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            let mut heard = Vec::new();
            for reply in script {
                let mut buf = [0u8; 4096];
                let n = socket.read(&mut buf).unwrap_or(0);
                heard.extend_from_slice(&buf[..n]);
                socket.write_all(reply).unwrap();
            }
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).unwrap_or(0);
            heard.extend_from_slice(&buf[..n]);
            let _ = sender.send(heard);
        }
    });
    (port, receiver)
}

#[test]
fn a_command_is_an_array_of_bulk_strings() {
    assert_eq!(
        encode(&words(&["SET", "k", "héllo"])),
        b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$6\r\nh\xc3\xa9llo\r\n"
    );
    assert_eq!(encode(&[Vec::new()]), b"*1\r\n$0\r\n\r\n");
}

#[test]
fn every_reply_type_decodes() {
    assert_eq!(parse(b"+OK\r\n").unwrap(), Reply::Status("OK".to_string()));
    assert_eq!(
        parse(b"-ERR no\r\n").unwrap(),
        Reply::Error("ERR no".to_string())
    );
    assert_eq!(parse(b":-42\r\n").unwrap(), Reply::Integer(-42));
    assert_eq!(
        parse(b"$7\r\nhi\r\nyou\r\n").unwrap(),
        Reply::Bulk(Some(b"hi\r\nyou".to_vec()))
    );
    assert_eq!(parse(b"$0\r\n\r\n").unwrap(), Reply::Bulk(Some(Vec::new())));
    assert_eq!(parse(b"$-1\r\n").unwrap(), Reply::Bulk(None));
    assert_eq!(parse(b"*-1\r\n").unwrap(), Reply::Array(None));
    assert_eq!(parse(b"*0\r\n").unwrap(), Reply::Array(Some(Vec::new())));
    assert_eq!(
        parse(b"*2\r\n*2\r\n:1\r\n$-1\r\n+x\r\n").unwrap(),
        Reply::Array(Some(vec![
            Reply::Array(Some(vec![Reply::Integer(1), Reply::Bulk(None)])),
            Reply::Status("x".to_string()),
        ]))
    );
}

#[test]
fn a_truncated_malformed_oversized_or_too_deep_reply_is_an_error() {
    let cases: [(&[u8], &str); 8] = [
        (b"", "the server closed the connection"),
        (
            b"+OK",
            "the server sent a reply that breaks off or has no end",
        ),
        (
            b"$5\r\nhel",
            "the server closed the connection in the middle of a reply",
        ),
        (b"$2\r\nhiya", "the server sent a malformed reply '2'"),
        (b":x\r\n", "the server sent a malformed reply 'x'"),
        (b"!3\r\n", "the server sent a malformed reply '3'"),
        (
            b"$600000000\r\n",
            "the server sent a length of 600000000, more than the 536870912 khipu accepts",
        ),
        (b"*-2\r\n", "the server sent a malformed reply '-2'"),
    ];
    for (bytes, expected) in cases {
        assert_eq!(parse(bytes).unwrap_err().to_string(), expected);
    }
    assert_eq!(
        parse(&b"*1\r\n".repeat(40)).unwrap_err().to_string(),
        "the server sent arrays nested more than 32 deep"
    );
    let junk = [b"!".as_slice(), &[b'x'; 5000], b"\r\n"].concat();
    assert_eq!(
        parse(&junk).unwrap_err().to_string(),
        format!("the server sent a malformed reply '{}...'", "x".repeat(64))
    );
    let long = [b"+".as_slice(), &[b'a'; 2 * 1024 * 1024]].concat();
    assert_eq!(
        parse(&long).unwrap_err().to_string(),
        "the server sent a reply that breaks off or has no end"
    );
}

#[test]
fn replies_map_to_khipu_values() {
    let shown = |reply| format!("{:?}", value(reply).unwrap());
    assert_eq!(shown(Reply::Bulk(Some(b"hi".to_vec()))), "\"hi\"");
    assert_eq!(shown(Reply::Integer(7)), "7");
    assert_eq!(shown(Reply::Bulk(None)), "none");
    assert_eq!(shown(Reply::Array(None)), "none");
    assert_eq!(shown(Reply::Status("OK".to_string())), "\"OK\"");
    assert!(matches!(
        value(Reply::Bulk(Some(vec![0, 255]))).unwrap(),
        Value::Bytes(bytes) if *bytes == [0, 255]
    ));
    assert_eq!(
        shown(Reply::Array(Some(vec![
            Reply::Bulk(Some(b"a".to_vec())),
            Reply::Array(Some(vec![Reply::Integer(1), Reply::Bulk(None)])),
        ]))),
        "[\"a\", [1, none]]"
    );
    assert_eq!(
        value(Reply::Array(Some(vec![Reply::Error(
            "WRONGTYPE Operation against a key holding the wrong kind of value".to_string()
        )])))
        .unwrap_err(),
        "redis error WRONGTYPE: Operation against a key holding the wrong kind of value"
    );
    let pairs = Reply::Array(Some(vec![
        Reply::Bulk(Some(b"name".to_vec())),
        Reply::Bulk(Some(b"Ada".to_vec())),
        Reply::Bulk(Some(b"age".to_vec())),
        Reply::Bulk(Some(b"36".to_vec())),
    ]));
    assert_eq!(
        format!("{:?}", record(pairs).unwrap()),
        "{name: \"Ada\", age: \"36\"}"
    );
    assert_eq!(
        format!("{:?}", record(Reply::Array(Some(Vec::new()))).unwrap()),
        "{}"
    );
}

#[test]
fn a_server_error_takes_the_code_from_its_first_word() {
    assert_eq!(
        failed("ERR unknown command 'GETX', with args beginning with: 'a' "),
        "redis error ERR: unknown command 'GETX', with args beginning with: 'a'"
    );
    assert_eq!(failed("oops"), "redis error: oops");
    assert_eq!(failed("not a code"), "redis error: not a code");
}

#[test]
fn auth_and_select_run_on_connect_when_the_url_asks() {
    let (connection, output) = scripted("redis://ada:s%40cret@h/3", b"+OK\r\n+OK\r\n");
    assert!(connection.is_ok());
    let expected = [
        encode(&words(&["AUTH", "ada", "s@cret"])),
        encode(&words(&["SELECT", "3"])),
    ]
    .concat();
    assert_eq!(*output.lock().unwrap(), expected);

    let (_, output) = scripted("redis://:secret@h", b"+OK\r\n");
    assert_eq!(*output.lock().unwrap(), encode(&words(&["AUTH", "secret"])));

    let (connection, output) = scripted("redis://h", b"");
    assert!(connection.is_ok());
    assert!(output.lock().unwrap().is_empty());

    let (connection, _) = scripted(
        "redis://:wrong@h",
        b"-WRONGPASS invalid username-password pair or user is disabled.\r\n",
    );
    assert_eq!(
        connection.err().unwrap(),
        "redis error WRONGPASS: invalid username-password pair or user is disabled."
    );
    let (connection, _) = scripted("redis://h/99", b"-ERR DB index is out of range\r\n");
    assert_eq!(
        connection.err().unwrap(),
        "redis error ERR: DB index is out of range"
    );
}

#[test]
fn a_server_error_leaves_the_connection_usable_and_a_lost_one_breaks_it() {
    let (connection, _) = scripted("redis://h", b"-ERR wrong\r\n$1\r\nv\r\n");
    let mut connection = connection.unwrap();
    assert_eq!(
        connection.call(&words(&["GET"])).unwrap_err(),
        "redis error ERR: wrong"
    );
    assert!(!connection.broken);
    assert_eq!(
        connection.call(&words(&["GET", "k"])).unwrap(),
        Reply::Bulk(Some(b"v".to_vec()))
    );
    assert_eq!(
        connection.call(&words(&["GET", "k"])).unwrap_err(),
        "lost the connection to Redis: the server closed the connection"
    );
    assert!(connection.broken);
}

#[test]
fn a_url_gives_host_port_credentials_database_and_tls() {
    let config =
        Config::parse("rediss://ada:p%3Ass@cache.example.com:6380/2?sslrootcert=/r.crt").unwrap();
    assert_eq!(
        config,
        Config {
            host: "cache.example.com".to_string(),
            port: 6380,
            user: "ada".to_string(),
            password: "p:ss".to_string(),
            database: Some(2),
            tls: true,
            root: Some("/r.crt".to_string()),
        }
    );
    assert_eq!(config.place(), "cache.example.com:6380/2");
    let plain = Config::parse("redis://[::1]").unwrap();
    assert_eq!((plain.host.as_str(), plain.port), ("::1", 6379));
    assert_eq!(
        (plain.tls, plain.database, plain.password.as_str()),
        (false, None, "")
    );
    assert_eq!(plain.place(), "::1:6379/0");
    assert_eq!(Config::parse("redis://:pw@h").unwrap().password, "pw");
    assert_eq!(Config::parse("redis://:pw@h").unwrap().user, "");
    let at = Config::parse("rediss://:p%40w@h/0?sslrootcert=/certs/a@b.crt").unwrap();
    assert_eq!(
        (
            at.host.as_str(),
            at.password.as_str(),
            at.database,
            at.root.as_deref()
        ),
        ("h", "p@w", Some(0), Some("/certs/a@b.crt"))
    );
    let bare = Config::parse("redis://h?sslrootcert=/certs/a@b.crt").unwrap();
    assert_eq!(
        (
            bare.host.as_str(),
            bare.password.as_str(),
            bare.root.as_deref()
        ),
        ("h", "", Some("/certs/a@b.crt"))
    );
}

#[test]
fn a_bad_url_is_an_error_that_does_not_show_the_password() {
    let cases = [
        (
            "http://:secret@h",
            "a Redis URL should start with redis:// or rediss://, got 'http'",
        ),
        (
            ":secret@h",
            "the Redis URL has no scheme; it should start with redis:// or rediss://",
        ),
        ("redis://:secret@", "the Redis URL has no host"),
        (
            "redis://:secret@h:99999",
            "'port' should be a number from 1 to 65535, got '99999'",
        ),
        (
            "redis://:secret@h/zero",
            "'database' should be a whole number, got 'zero'",
        ),
        (
            "redis://:se?cret@h?pool=4",
            "the Redis URL has a parameter 'pool' that khipu does not know; it knows sslrootcert",
        ),
        (
            "redis://:se%3Fcret@h?pool=4",
            "the Redis URL has a parameter 'pool' that khipu does not know; it knows sslrootcert",
        ),
    ];
    for (url, expected) in cases {
        let error = Config::parse(url).unwrap_err();
        assert_eq!(error, expected, "for {url}");
        assert!(!error.contains("cret"));
    }
    for url in [
        "redis://:se/cret@h",
        "redis://ada:se/cret@h/0",
        "redis://ada:1/cret@h",
        "redis://:se?c=re/t@h",
        "redis://:se?cr/et@h?sslrootcert=/a@b.crt",
        "redis:se@cret://h",
    ] {
        let error = Config::parse(url).unwrap_err();
        assert_eq!(
            error,
            "the Redis URL has an @ outside the user name and password; write @, / and ? in a password as %40, %2F and %3F",
            "for {url}"
        );
    }
}

#[test]
fn a_connection_that_loses_the_server_is_closed_and_the_pool_opens_another() {
    static SCRIPT: &[&[u8]] = &[b"$1\r\nv\r\n"];
    let (port, heard) = serve(SCRIPT);
    let url = format!("redis://127.0.0.1:{port}");
    let (id, owned) = db::pool::connect("redis", &url).unwrap();
    assert!(!owned);
    assert_eq!(db::pool::counts(id), (1, 1));
    let get = |key: &str| {
        db::redis_run(&[
            Value::Number(id as f64),
            Value::str("GET"),
            Value::list(vec![Value::str(key)]),
            Value::str("value"),
        ])
    };
    assert!(matches!(get("k").unwrap(), Value::Str(text) if text.as_str() == "v"));
    assert_eq!(
        get("k").unwrap_err(),
        "lost the connection to Redis: the server closed the connection"
    );
    assert_eq!(db::pool::counts(id), (0, 0));
    assert_eq!(
        heard.recv().unwrap(),
        encode(&words(&["GET", "k"])).repeat(2)
    );
    assert!(get("k").is_ok());
    assert_eq!(db::pool::counts(id), (1, 1));
}

#[test]
fn a_subscription_is_a_channel_of_records_outside_the_pool() {
    static SCRIPT: &[&[u8]] = &[
        b"*3\r\n$9\r\nsubscribe\r\n$4\r\nnews\r\n:1\r\n*3\r\n$7\r\nmessage\r\n$4\r\nnews\r\n$5\r\nhello\r\n",
    ];
    let (port, heard) = serve(SCRIPT);
    let url = format!("redis://127.0.0.1:{port}");
    let id = db::pool::connect("redis", &url).unwrap().0;
    let source = format!(
        "let r = Redis.connect(\"{url}\")\nlet news = r.subscribe([\"news\"])\nlet idle = channel()\nlet got = \"\"\nselect {{\n    item = receive(idle) => got = \"idle\"\n    message = receive(news) => got = message.channel + \" \" + message.message\n}}\nclose(news)\nassert_eq(receive(news), none)\ngot"
    );
    assert_eq!(crate::testing::string(&source), "news hello");
    assert_eq!(db::pool::counts(id), (0, 0));
    assert_eq!(
        heard.recv().unwrap(),
        encode(&words(&["SUBSCRIBE", "news"]))
    );
}

#[test]
fn the_module_names_bad_arguments_and_handles_of_the_wrong_kind() {
    assert_eq!(
        crate::testing::error("let x = 1\nRedis.connect(\"http://:secret@h\")").message,
        "a Redis URL should start with redis:// or rediss://, got 'http'"
    );
    assert_eq!(
        crate::testing::error("Redis { pool: 999999999 }.set(\"k\", [1])").message,
        "'value' should be a string or a number, got list"
    );
    assert_eq!(
        crate::testing::error("Redis { pool: 999999999 }.hset(\"k\", \"f\", { a: 1 })").message,
        "'value' should be a string or a number, got record"
    );
    assert_eq!(
        crate::testing::error("Redis { pool: 999999999 }.command(\"MSET\", [\"a\", 1, none])")
            .message,
        "'args[2]' should be a string or a number, got none"
    );
    assert_eq!(
        crate::testing::error("Redis { pool: 999999999 }.command(\" \", [])").message,
        "'name' should be a Redis command, got ''"
    );
    assert_eq!(
        crate::testing::error("Redis { pool: 999999999 }.subscribe([])").message,
        "'channels' should name at least one channel, got an empty list"
    );
    assert_eq!(
        crate::testing::error("Redis { pool: 999999999 }.get(\"k\")").message,
        "this database handle was not made by connect"
    );
    let memory = db::pool::connect("sqlite", ":memory:").unwrap().0;
    assert_eq!(
        crate::testing::error(&format!("Redis {{ pool: {memory} }}.get(\"k\")")).message,
        "this handle was made for a database, not by Redis.connect"
    );
    db::pool::release(memory);
    static SCRIPT: &[&[u8]] = &[];
    let (port, _) = serve(SCRIPT);
    let redis = db::pool::connect("redis", &format!("redis://127.0.0.1:{port}"))
        .unwrap()
        .0;
    assert_eq!(
        crate::testing::error(&format!(
            "Database {{ pool: {redis} }}.query(\"select 1\", [])"
        ))
        .message,
        "this handle was made by Redis.connect, and Redis does not run SQL"
    );
}

const EVERY_METHOD: &str = r#"
r.del("khipu:s")
r.set("khipu:s", "héllo")
assert_eq(r.get("khipu:s"), "héllo")
assert_eq(r.exists("khipu:s"), true)
assert_eq(r.get("khipu:missing"), none)
r.set("khipu:n", 41)
assert_eq(r.incr("khipu:n"), 42)
assert_eq(r.ttl("khipu:n"), -1)
assert_eq(r.expire("khipu:n", 100), true)
assert_eq(r.ttl("khipu:n") > 98, true)
assert_eq(r.expire("khipu:missing", 100), false)
assert_eq(r.ttl("khipu:missing"), -2)
r.set_for("khipu:short", "soon gone", 1)
assert_eq(r.get("khipu:short"), "soon gone")
r.del("khipu:h")
assert_eq(r.hset("khipu:h", "name", "Ada"), 1)
assert_eq(r.hset("khipu:h", "born", 1815), 1)
assert_eq(r.hget("khipu:h", "born"), "1815")
assert_eq(r.hgetall("khipu:h"), { name: "Ada", born: "1815" })
assert_eq(r.hdel("khipu:h", "born"), 1)
assert_eq(r.hgetall("khipu:h"), { name: "Ada" })
assert_eq(r.hgetall("khipu:missing"), {})
r.del("khipu:l")
assert_eq(r.rpush("khipu:l", "b"), 1)
assert_eq(r.rpush("khipu:l", 3), 2)
assert_eq(r.lpush("khipu:l", "a"), 3)
assert_eq(r.lrange("khipu:l", 0, -1), ["a", "b", "3"])
assert_eq(r.llen("khipu:l"), 3)
assert_eq(r.lpop("khipu:l"), "a")
assert_eq(r.rpop("khipu:l"), "3")
assert_eq(r.lpop("khipu:missing"), none)
assert_eq(r.command("PING", []), "PONG")
assert_eq(r.command("MSET", ["khipu:a", 1, "khipu:b", 2.5]), "OK")
assert_eq(r.command("MGET", ["khipu:a", "khipu:b", "khipu:missing"]), ["1", "2.5", none])
assert_eq(r.command("CONFIG GET", ["maxmemory"]).len(), 2)
assert_eq(r.del("khipu:s"), 1)
assert_eq(r.exists("khipu:s"), false)
"#;

#[test]
fn a_real_server_runs_every_method_expires_keys_and_delivers_messages() {
    let Ok(url) = std::env::var("KHIPU_REDIS_URL") else {
        println!("skipped: set KHIPU_REDIS_URL to run against a real Redis");
        return;
    };
    let mut interpreter = crate::interpreter::Interpreter::new();
    let mut run = |source: &str| crate::testing::run_in(&mut interpreter, source);
    run(&format!("let r = Redis.connect(\"{url}\")")).unwrap();
    run(EVERY_METHOD).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    run("assert_eq(r.get(\"khipu:short\"), none)").unwrap();
    let error = run("r.set(\"khipu:s\", \"x\")\nr.lpush(\"khipu:s\", \"y\")").unwrap_err();
    assert_eq!(
        error.message,
        "redis error WRONGTYPE: Operation against a key holding the wrong kind of value"
    );
    assert_eq!(error.line, 2);

    let id = db::pool::connect("redis", &url).unwrap().0;
    let (open, idle) = db::pool::counts(id);
    assert_eq!(open, idle, "every connection went back to the pool");
    run(&format!(
        "let other = Redis.connect(\"{url}\")\nlet news = r.subscribe([\"khipu:news\", \"khipu:sport\"])\nassert_eq(other.publish(\"khipu:news\", \"hello\"), 1)\nassert_eq(receive(news), {{ channel: \"khipu:news\", message: \"hello\" }})\nlet idle = channel()\nlet got = none\nother.publish(\"khipu:sport\", 3)\nselect {{\n    item = receive(idle) => got = item\n    message = receive(news) => got = message\n}}\nassert_eq(got, {{ channel: \"khipu:sport\", message: \"3\" }})\nclose(news)\nassert_eq(receive(news), none)"
    ))
    .unwrap();
    assert_eq!(db::pool::counts(id), (open, idle));
    run("for i in range(200) {\n    r.set(\"khipu:i\", i)\n    assert_eq(r.get(\"khipu:i\"), i.to_string())\n}\nr.command(\"DEL\", [\"khipu:i\", \"khipu:n\", \"khipu:h\", \"khipu:l\", \"khipu:a\", \"khipu:b\", \"khipu:s\"])")
        .unwrap();
    let (open, idle) = db::pool::counts(id);
    assert_eq!(open, idle);
    assert!(open <= 2, "{open} connections for one caller");
    run("r.close()").unwrap();
    assert_eq!(db::pool::counts(id), (0, 0));
}

#[test]
fn closing_a_subscription_ends_its_channel_without_waiting_for_the_listener() {
    let closed = Arc::new(AtomicBool::new(false));
    let channel = crate::task::endpoint(|channel| {
        Arc::new(Subscription {
            socket: None,
            closed: Arc::clone(&closed),
            channel,
        })
    });
    crate::task::close(&[Value::Channel(Arc::clone(&channel))]).unwrap();
    assert!(closed.load(Ordering::SeqCst));
    assert!(matches!(
        crate::task::receive(&[Value::Channel(channel)]).unwrap(),
        Value::None
    ));
    let (connection, output) = scripted("redis://h", b"");
    assert_eq!(
        subscribe(connection.unwrap(), &words(&["SUBSCRIBE", "news"]))
            .err()
            .unwrap(),
        "this Redis connection has no socket of its own to hang up, so it cannot subscribe"
    );
    assert!(output.lock().unwrap().is_empty());
}
