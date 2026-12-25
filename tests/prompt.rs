#![cfg(unix)]

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::FromRawFd;
use std::process::{Child, Command};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

struct Terminal {
    keys: File,
    shown: Receiver<Vec<u8>>,
    text: String,
    child: Child,
}

fn pair() -> (File, File) {
    let (mut ours, mut theirs) = (0, 0);
    use std::ptr::null_mut;
    // SAFETY: `openpty` writes one open descriptor into each of the two
    // numbers when it gives 0, and nothing else owns them.
    unsafe {
        let made = libc::openpty(
            &raw mut ours,
            &raw mut theirs,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert_eq!(made, 0, "no terminal could be opened");
        (File::from_raw_fd(ours), File::from_raw_fd(theirs))
    }
}

impl Terminal {
    fn open(history: &std::path::Path) -> Self {
        let (keys, theirs) = pair();
        let child = Command::new(env!("CARGO_BIN_EXE_khipu"))
            .env("KHIPU_HISTORY", history)
            .env("TERM", "xterm")
            .stdin(theirs.try_clone().unwrap())
            .stdout(theirs.try_clone().unwrap())
            .stderr(theirs)
            .spawn()
            .unwrap();
        let mut screen = keys.try_clone().unwrap();
        let (send, shown) = channel();
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(count @ 1..) = screen.read(&mut bytes) {
                if send.send(bytes[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        Terminal {
            keys,
            shown,
            text: String::new(),
            child,
        }
    }

    fn until(&mut self, wanted: &str) -> String {
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(at) = self.text.find(wanted) {
                return self.text.drain(..at + wanted.len()).collect();
            }
            let left = until.saturating_duration_since(Instant::now());
            match self.shown.recv_timeout(left) {
                Ok(bytes) => self.text.push_str(&String::from_utf8_lossy(&bytes)),
                Err(_) => panic!("never showed {wanted:?}, only {:?}", self.text),
            }
        }
    }

    fn enter(&mut self, keys: &str) {
        self.until("\x1b[?2004h");
        self.keys.write_all(keys.as_bytes()).unwrap();
    }

    fn stop(&self) {
        std::thread::sleep(Duration::from_millis(300));
        let id = self.child.id().to_string();
        let sent = Command::new("kill").args(["-INT", &id]).status().unwrap();
        assert!(sent.success());
    }
}

#[test]
fn the_prompt_in_a_terminal_edits_stops_and_remembers() {
    let dir = std::env::temp_dir().join(format!("khipu-terminal-{}", std::process::id()));
    let history = dir.join("history");
    let mut terminal = Terminal::open(&history);
    terminal.until(":help lists the commands");
    terminal.enter("let kept = 41\r");
    terminal.enter("kep\t + 1\r");
    terminal.until("= 42\r\n");
    terminal.enter("while true {\r}\r");
    terminal.until("\x1b[?2004l");
    terminal.stop();
    terminal.until("stopped on line 1\r\n");
    terminal.enter("receive(channel())\r");
    terminal.until("deadlock");
    terminal.enter("spawn(fn() { [1][2] })\r");
    terminal.enter("kept\r");
    terminal.until("= 41\r\n");
    terminal.enter("\x12+ 1\r");
    terminal.until("= 42\r\n");
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    for _ in 0..2 {
        terminal.enter(&format!("Http.serve({port}, fn(r) {{ return r }})\r"));
        terminal.until("listening on");
        std::thread::sleep(Duration::from_millis(300));
        std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        terminal.stop();
    }
    terminal.enter("\x04");
    assert!(terminal.child.wait().unwrap().success());
    let kept = std::fs::read_to_string(&history).unwrap();
    assert!(kept.starts_with("\"let kept = 41\"\n\"kept + 1\"\n\"while true {\\n}\"\n"));
    std::fs::remove_dir_all(dir).unwrap();
}
