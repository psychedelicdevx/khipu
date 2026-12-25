use std::any::Any;
use std::collections::VecDeque;
use std::sync::{Arc, Weak};

use crate::task::{self, Channel, Endpoint, Slot};

const LONGEST: usize = 1 << 20;
const MOST_BYTES: usize = 4 << 20;
const MOST_LINES: usize = 4096;

pub struct Source {
    what: &'static str,
    channel: Weak<Channel>,
    held: Option<Arc<dyn Any + Send + Sync>>,
}

impl Endpoint for Source {
    fn send(&self, _: &crate::value::Value) -> Result<bool, String> {
        Err(format!("{} cannot be sent values", self.what))
    }

    fn close(&self, _: u16, _: &str) {
        if let Some(channel) = self.channel.upgrade() {
            task::seal(&channel);
        }
    }

    fn protocol(&self) -> Option<String> {
        None
    }

    fn held(&self) -> Option<Arc<dyn Any + Send + Sync>> {
        self.held.clone()
    }
}

#[must_use]
pub fn channel(what: &'static str) -> Arc<Channel> {
    channel_of(what, None)
}

#[must_use]
pub fn channel_of(what: &'static str, held: Option<Arc<dyn Any + Send + Sync>>) -> Arc<Channel> {
    task::endpoint(|channel| {
        Arc::new(Source {
            what,
            channel: channel.clone(),
            held,
        })
    })
}

#[derive(Debug, PartialEq)]
pub enum Room {
    Free,
    Full,
    Gone,
}

pub struct Lines {
    channel: Weak<Channel>,
    unread: VecDeque<usize>,
    bytes: usize,
    begun: Vec<u8>,
}

impl Lines {
    #[must_use]
    pub fn new(channel: &Arc<Channel>) -> Lines {
        Lines {
            channel: Arc::downgrade(channel),
            unread: VecDeque::new(),
            bytes: 0,
            begun: Vec::new(),
        }
    }

    pub fn room(&mut self) -> Room {
        let Some(channel) = self.channel.upgrade().filter(|channel| task::open(channel)) else {
            return Room::Gone;
        };
        let waiting = task::pending(&channel);
        while self.unread.len() > waiting {
            self.bytes -= self.unread.pop_front().unwrap_or(0);
        }
        if self.bytes >= MOST_BYTES || waiting >= MOST_LINES {
            Room::Full
        } else {
            Room::Free
        }
    }

    pub fn add(&mut self, more: &[u8]) {
        let mut rest = more;
        while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
            self.begun.extend_from_slice(&rest[..end]);
            if self.begun.last() == Some(&b'\r') {
                self.begun.pop();
            }
            self.deliver(self.begun.len());
            rest = &rest[end + 1..];
        }
        self.begun.extend_from_slice(rest);
        while self.begun.len() > LONGEST {
            let mut cut = LONGEST;
            while cut > LONGEST - 4 && self.begun[cut] & 0xc0 == 0x80 {
                cut -= 1;
            }
            self.deliver(cut);
        }
    }

    fn deliver(&mut self, len: usize) {
        let rest = self.begun.split_off(len);
        let line = std::mem::replace(&mut self.begun, rest);
        if let Some(channel) = self.channel.upgrade() {
            let line = match String::from_utf8(line) {
                Ok(line) => line,
                Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
            };
            self.bytes += line.len();
            self.unread.push_back(line.len());
            task::deliver(&channel, Slot::Str(line));
        }
    }

    pub fn break_off(&mut self) {
        if !self.begun.is_empty() {
            self.deliver(self.begun.len());
        }
    }

    pub fn end(&mut self) {
        self.break_off();
        if let Some(channel) = self.channel.upgrade() {
            task::seal(&channel);
        }
    }

    pub fn fail(&mut self, message: String) {
        self.break_off();
        if let Some(channel) = self.channel.upgrade() {
            task::fail(&channel, message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LONGEST, Lines, MOST_LINES, Room, channel};
    use crate::value::Value;

    #[test]
    fn lines_arrive_whole_however_they_are_cut() {
        let channel = channel("a test");
        let mut lines = Lines::new(&channel);
        lines.add(b"on");
        lines.add(b"e\r");
        lines.add("\ntwo\n\nfür".as_bytes());
        lines.end();
        let got: Vec<String> = (0..4).map(|_| channel.next().to_string()).collect();
        assert_eq!(got, ["one", "two", "", "für"]);
        assert!(matches!(channel.next(), Value::None));
    }

    #[test]
    fn a_line_without_an_end_comes_in_pieces_and_no_letter_is_cut() {
        let channel = channel("a test");
        let mut lines = Lines::new(&channel);
        lines.add("x".as_bytes());
        lines.add("ü".repeat(LONGEST).as_bytes());
        lines.end();
        let mut whole = String::new();
        while let Value::Str(piece) = channel.next() {
            assert!(piece.len() <= LONGEST);
            whole.push_str(&piece);
        }
        assert_eq!(whole, format!("x{}", "ü".repeat(LONGEST)));
    }

    #[test]
    fn a_reader_that_is_slow_or_gone_is_noticed() {
        let channel = channel("a test");
        let mut lines = Lines::new(&channel);
        assert_eq!(lines.room(), Room::Free);
        lines.add("\n".repeat(MOST_LINES).as_bytes());
        assert_eq!(lines.room(), Room::Full);
        let _ = channel.next();
        assert_eq!(lines.room(), Room::Free);
        lines.add("x".repeat(1 << 23).as_bytes());
        assert_eq!(lines.room(), Room::Full);
        while !matches!(channel.next(), Value::None) {}
        assert_eq!(lines.room(), Room::Free);
        crate::task::seal(&channel);
        assert_eq!(lines.room(), Room::Gone);
    }
}
