#![allow(dead_code)] // Each test binary uses the helpers it needs.

mod port;

use std::io::Read;
use std::net::TcpStream;
use std::process::Child;
use std::time::{Duration, Instant};

pub use port::free_port;

pub fn wait_until_listening(child: &mut Child, port: u16) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        if child.try_wait().unwrap().is_some() || Instant::now() >= deadline {
            let _ = child.kill();
            let mut said = String::new();
            if let Some(stderr) = &mut child.stderr {
                let _ = stderr.read_to_string(&mut said);
            }
            panic!("the server never listened on port {port}; it said:\n{said}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
