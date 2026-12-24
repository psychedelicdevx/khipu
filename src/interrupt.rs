use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::task::Wish;

pub const STOPPED: &str = "stopped";

static ASKED: AtomicBool = AtomicBool::new(false);
static WISH: Wish = Wish::new();

thread_local! {
    static STOPS: Cell<bool> = const { Cell::new(false) };
}

#[must_use]
pub fn asked() -> bool {
    STOPS.get() && ASKED.load(Ordering::Relaxed)
}

#[must_use]
pub fn wish() -> Option<&'static Wish> {
    STOPS.get().then_some(&WISH)
}

pub fn clear() {
    ASKED.store(false, Ordering::SeqCst);
    WISH.go_on();
}

pub fn ask() {
    ASKED.store(true, Ordering::SeqCst);
    WISH.stop();
}

#[cfg(not(target_arch = "wasm32"))]
pub fn listen() -> std::io::Result<()> {
    let mut signals = signal_hook::iterator::Signals::new([signal_hook::consts::SIGINT])?;
    let wake = crate::task::waker();
    STOPS.set(true);
    std::thread::spawn(move || {
        for _ in signals.forever() {
            if ASKED.load(Ordering::SeqCst) {
                println!();
                std::process::exit(130);
            }
            ask();
            wake();
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interpreter::Interpreter;
    use crate::parser::Parser;

    fn stops(source: &str) -> String {
        STOPS.set(true);
        clear();
        let wake = crate::task::waker();
        let asks = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            ask();
            wake();
        });
        let mut interpreter = Interpreter::new();
        let error = interpreter
            .run(&Parser::parse(source).unwrap())
            .unwrap_err();
        asks.join().unwrap();
        clear();
        let after = interpreter.run(&Parser::parse("1 + 1").unwrap()).unwrap();
        assert_eq!(after.unwrap().to_string(), "2");
        format!("{} {}", error.line, error.message)
    }

    #[test]
    fn whatever_the_program_is_doing_it_stops_and_the_session_goes_on() {
        let programs = [
            "let xs: list<any> = [1]\nwhile true {\n    xs[0] = \"${xs[0]}\".len()\n}",
            "let n = 0\nwhile true {\n    n = n + 1\n}",
            "let n = 0\nfor i in range(1000000000000) {\n    n = n + i % 3\n}",
            "let n = 0\nwhile true {\n    while n % 1000 < 999 {\n        n = n + 1\n    }\n    n = n + 1\n}",
            "fn fib(n: number) -> number {\n    if n < 2 {\n        return n\n    }\n    return fib(n - 1) + fib(n - 2)\n}\nfib(80)",
            "let c = channel()\nspawn(fn() {\n    let n = 0\n    for i in range(3000000000) {\n        n = n + i % 3\n    }\n})\nreceive(c)",
            "Time.sleep(60)",
        ];
        let stopped = programs.map(stops);
        let wrong: Vec<_> = stopped
            .iter()
            .filter(|error| !error.ends_with(" stopped"))
            .collect();
        assert!(wrong.is_empty(), "{stopped:?}");
        assert_eq!(stopped[5], "8 stopped");
    }
}
