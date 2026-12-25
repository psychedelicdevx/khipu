use std::any::Any;
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::os::fd::RawFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::lock;
use crate::poll::Poller;
use crate::task::{self, BLOCKED, Parked};

const TICK: Duration = Duration::from_millis(50);
const HELPERS: usize = 64;

#[derive(Clone, Copy, PartialEq)]
pub enum Turn {
    Early,
    Late,
    Stopping,
}

#[derive(Clone, Copy, Default)]
pub struct Want {
    pub read: bool,
    pub write: bool,
}

pub struct Gate {
    fd: RawFd,
    token: u64,
    stops: bool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    shut: bool,
    until: HashMap<u64, Option<Instant>>,
    parked: Vec<(Parked, Want, Option<Instant>)>,
}

static TOKENS: AtomicU64 = AtomicU64::new(1);
static THREADS: AtomicU64 = AtomicU64::new(u64::MAX);

thread_local! {
    static THREAD: Cell<u64> = Cell::new(THREADS.fetch_sub(1, Ordering::Relaxed));
}

pub fn me() -> u64 {
    task::running().map_or_else(|| THREAD.get(), |(_, task)| task)
}

fn passed(until: Option<Instant>, now: Instant) -> bool {
    until.is_some_and(|until| now >= until)
}

impl Gate {
    pub fn new(fd: RawFd, stops: bool) -> Arc<Gate> {
        Arc::new(Gate {
            fd,
            token: TOKENS.fetch_add(1, Ordering::Relaxed),
            stops,
            state: Mutex::default(),
        })
    }

    fn stopping(&self) -> bool {
        self.stops && crate::http::is_shutdown()
    }

    pub fn wait<T>(
        self: &Arc<Self>,
        limit: Option<Duration>,
        mut attempt: impl FnMut(Turn) -> Result<T, Want>,
    ) -> Result<T, String> {
        let until = {
            let mut state = lock(&self.state);
            let from_now = || limit.and_then(|limit| Instant::now().checked_add(limit));
            *state.until.entry(me()).or_insert_with(from_now)
        };
        loop {
            let turn = if passed(until, Instant::now()) {
                Turn::Late
            } else if self.stopping() {
                Turn::Stopping
            } else {
                Turn::Early
            };
            let want = match attempt(turn) {
                Ok(done) => {
                    lock(&self.state).until.remove(&me());
                    return Ok(done);
                }
                Err(want) => want,
            };
            if let Some(parked) = Parked::begin() {
                self.park(parked, want, until)?;
                return Err(BLOCKED.to_string());
            }
            let left = until.map_or(Duration::MAX, |until| {
                until.saturating_duration_since(Instant::now())
            });
            let _ = crate::poll::ready(self.fd, want.read, want.write, left.min(TICK));
        }
    }

    fn park(
        self: &Arc<Self>,
        parked: Parked,
        want: Want,
        until: Option<Instant>,
    ) -> Result<(), String> {
        let reactor = reactor()?;
        let mut gates = lock(&reactor.gates);
        let mut state = lock(&self.state);
        if state.shut {
            parked.wake();
            return Ok(());
        }
        state.parked.push((parked, want, until));
        let read = state.parked.iter().any(|(_, want, _)| want.read);
        let write = state.parked.iter().any(|(_, want, _)| want.write);
        if (read || write)
            && let Err(error) = reactor.poller.arm_for(self.fd, self.token, read, write)
        {
            if let Some((parked, ..)) = state.parked.pop() {
                parked.wake();
            }
            return Err(format!("cannot wait for a connection: {error}"));
        }
        gates.insert(self.token, Arc::clone(self));
        reactor.thread.unpark();
        Ok(())
    }

    pub fn shut(&self) {
        lock(&self.state).shut = true;
    }

    pub fn release(&self) {
        let parked = std::mem::take(&mut lock(&self.state).parked);
        for (parked, ..) in parked {
            parked.wake();
        }
    }

    fn due(&self, now: Instant) -> bool {
        let stopping = self.stopping();
        lock(&self.state)
            .parked
            .iter()
            .any(|(_, want, until)| stopping || passed(*until, now) || !(want.read || want.write))
    }
}

struct Reactor {
    poller: Arc<Poller>,
    gates: Arc<Mutex<HashMap<u64, Arc<Gate>>>>,
    thread: std::thread::Thread,
}

static REACTOR: OnceLock<Reactor> = OnceLock::new();
static STARTING: Mutex<()> = Mutex::new(());

fn reactor() -> Result<&'static Reactor, String> {
    if let Some(reactor) = REACTOR.get() {
        return Ok(reactor);
    }
    let _starting = lock(&STARTING);
    if let Some(reactor) = REACTOR.get() {
        return Ok(reactor);
    }
    let failed = |error: std::io::Error| format!("cannot start the event loop: {error}");
    let poller = Arc::new(Poller::new().map_err(failed)?);
    let gates = Arc::default();
    let (ours, held) = (Arc::clone(&poller), Arc::clone(&gates));
    let thread = std::thread::Builder::new()
        .name("khipu-net".to_string())
        .spawn(move || watch(&ours, &held))
        .map_err(failed)?;
    Ok(REACTOR.get_or_init(|| Reactor {
        poller,
        gates,
        thread: thread.thread().clone(),
    }))
}

fn watch(poller: &Poller, gates: &Mutex<HashMap<u64, Arc<Gate>>>) {
    let mut tokens = Vec::new();
    let mut swept = Instant::now();
    loop {
        if lock(gates).is_empty() {
            std::thread::park();
        }
        tokens.clear();
        if poller.wait(&mut tokens, TICK).is_err() {
            std::thread::sleep(TICK);
        }
        for token in &tokens {
            let gate = lock(gates).remove(token);
            if let Some(gate) = gate {
                gate.release();
            }
        }
        if swept.elapsed() >= TICK {
            swept = Instant::now();
            let all: Vec<Arc<Gate>> = lock(gates).values().cloned().collect();
            for gate in all.into_iter().filter(|gate| gate.due(swept)) {
                gate.release();
            }
            lock(gates).retain(|_, gate| !lock(&gate.state).parked.is_empty());
        }
    }
}

type Job = Box<dyn FnOnce() + Send>;
type Answer = Option<Box<dyn Any + Send>>;

static JOBS: Mutex<(VecDeque<Job>, usize)> = Mutex::new((VecDeque::new(), 0));
static ANSWERS: Mutex<Option<HashMap<u64, Answer>>> = Mutex::new(None);

pub fn aside<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let Some((_, me)) = task::running() else {
        return Ok(run());
    };
    {
        let mut answers = lock(&ANSWERS);
        let answers = answers.get_or_insert_default();
        if let Some(answer) = answers.get_mut(&me).and_then(Option::take) {
            answers.remove(&me);
            return answer
                .downcast()
                .map(|answer| *answer)
                .map_err(|_| "internal error: an answer for another call".to_string());
        }
        if answers.contains_key(&me) {
            return Err(BLOCKED.to_string());
        }
        answers.insert(me, None);
    }
    let parked = Parked::begin();
    let job = Box::new(move || {
        let answer = run();
        lock(&ANSWERS)
            .get_or_insert_default()
            .insert(me, Some(Box::new(answer)));
        if let Some(parked) = parked {
            parked.wake();
        }
    });
    let mut jobs = lock(&JOBS);
    jobs.0.push_back(job);
    if jobs.1 < HELPERS {
        let started = std::thread::Builder::new()
            .name("khipu-net-help".to_string())
            .spawn(help);
        match started {
            Ok(_) => jobs.1 += 1,
            Err(error) if jobs.1 == 0 => {
                jobs.0.pop_back();
                return Err(format!("cannot start the event loop: {error}"));
            }
            Err(_) => {}
        }
    }
    Err(BLOCKED.to_string())
}

fn help() {
    loop {
        let mut jobs = lock(&JOBS);
        let Some(job) = jobs.0.pop_front() else {
            jobs.1 -= 1;
            return;
        };
        drop(jobs);
        job();
    }
}
