use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use crate::task::{self, Channel, Endpoint, Slot};
use crate::value::Value;

const ROOM: usize = 1024;

struct Timer {
    due: Instant,
    began: Instant,
    every: Option<f64>,
    tick: f64,
    channel: Weak<Channel>,
}

impl PartialEq for Timer {
    fn eq(&self, other: &Self) -> bool {
        self.due == other.due
    }
}

impl Eq for Timer {}

impl PartialOrd for Timer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Timer {
    fn cmp(&self, other: &Self) -> Ordering {
        other.due.cmp(&self.due)
    }
}

impl Timer {
    fn wanted(&self) -> bool {
        self.channel
            .upgrade()
            .is_some_and(|channel| channel.unread().is_some())
    }

    fn ring(mut self, now: Instant) -> Option<Timer> {
        let channel = self.channel.upgrade()?;
        if channel.unread()? == 0 {
            task::deliver(&channel, Slot::Number(self.tick));
        }
        let Some(every) = self.every else {
            task::seal(&channel);
            return None;
        };
        let passed = (now - self.began).as_secs_f64() / every;
        self.tick = passed.floor().max(self.tick) + 1.0;
        self.due = self.began + Duration::from_secs_f64(self.tick * every);
        Some(self)
    }
}

#[derive(Default)]
struct Timers {
    waiting: Mutex<(BinaryHeap<Timer>, usize)>,
    sooner: Condvar,
}

impl Timers {
    fn add(&self, timer: Timer) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let (timers, room) = &mut *waiting;
        if timers.len() >= *room {
            timers.retain(Timer::wanted);
            *room = ROOM.max(timers.len() * 2);
        }
        let first = timers.peek().is_none_or(|next| timer.due < next.due);
        timers.push(timer);
        drop(waiting);
        if first {
            self.sooner.notify_one();
        }
    }

    fn run(&self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let now = Instant::now();
            let mut due = Vec::new();
            while waiting.0.peek().is_some_and(|timer| timer.due <= now) {
                due.extend(waiting.0.pop());
            }
            if !due.is_empty() {
                drop(waiting);
                let again: Vec<Timer> = due.into_iter().filter_map(|t| t.ring(now)).collect();
                waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
                waiting.0.extend(again);
                continue;
            }
            let next = waiting.0.peek().map(|timer| timer.due - now);
            waiting = match next {
                Some(left) => {
                    self.sooner
                        .wait_timeout(waiting, left)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .sooner
                    .wait(waiting)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
    }
}

fn timers() -> &'static Timers {
    static TIMERS: OnceLock<&'static Timers> = OnceLock::new();
    TIMERS.get_or_init(|| {
        let timers = Box::leak(Box::<Timers>::default());
        std::thread::Builder::new()
            .name("khipu-timer".to_string())
            .spawn(|| timers.run())
            .expect("could not start the thread of the timers");
        timers
    })
}

struct Clockwork;

impl Endpoint for Clockwork {
    fn send(&self, _: &Value) -> Result<bool, String> {
        Err("a timer cannot be sent values".to_string())
    }

    fn close(&self, _: u16, _: &str) {}

    fn protocol(&self) -> Option<String> {
        None
    }

    fn timed(&self) -> bool {
        true
    }
}

#[must_use]
pub fn start(seconds: f64, again: bool) -> Arc<Channel> {
    let channel = task::endpoint(|_| Arc::new(Clockwork));
    let began = Instant::now();
    timers().add(Timer {
        due: began + Duration::from_secs_f64(seconds),
        began,
        every: again.then_some(seconds),
        tick: 1.0,
        channel: Arc::downgrade(&channel),
    });
    channel
}

#[cfg(test)]
mod tests;
