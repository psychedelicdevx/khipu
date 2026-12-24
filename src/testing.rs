use crate::checker::Files;
use crate::error::Error;
use crate::interpreter::{Interpreter, Value};
use crate::{lexer::lex, parser::Parser};

pub(crate) fn run(source: &str) -> Result<Option<Value>, Error> {
    let program = Parser::parse(source)?;
    Interpreter::new().run_main(&program)
}

pub(crate) fn number(source: &str) -> f64 {
    match run(source).unwrap() {
        Some(Value::Number(n)) => n,
        other => panic!("expected a number, got {other:?}"),
    }
}

pub(crate) fn boolean(source: &str) -> bool {
    match run(source).unwrap() {
        Some(Value::Bool(b)) => b,
        other => panic!("expected a bool, got {other:?}"),
    }
}

pub(crate) fn error(source: &str) -> Error {
    run(source).unwrap_err()
}

pub(crate) fn error_within(source: &'static str, seconds: u64) -> Error {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(run(source).unwrap_err());
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(seconds))
        .expect("the program did not fail in time: a task from another test may still be live")
}

pub(crate) fn run_in(interpreter: &mut Interpreter, source: &str) -> Result<Option<Value>, Error> {
    let program = Parser::new(lex(source)?).parse_program()?;
    interpreter.run(&program)
}

pub(crate) fn string(source: &str) -> String {
    match run(source).unwrap() {
        Some(Value::Str(s)) => s.to_string(),
        other => panic!("expected a string, got {other:?}"),
    }
}

pub(crate) fn run_files(name: &str, files: &[(&str, &str)]) -> Result<Option<Value>, Error> {
    let dir = std::env::temp_dir().join(format!("khipu-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (file, source) in files {
        std::fs::write(dir.join(file), source).unwrap();
    }
    let main = std::fs::read_to_string(dir.join("main.kp")).unwrap();
    let program = Parser::new(lex(&main)?).parse_program()?;
    let result = Interpreter::beside(Files::of(&dir.join("main.kp"))).run(&program);
    std::fs::remove_dir_all(&dir).unwrap();
    result
}
