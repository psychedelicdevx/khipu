use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Once, PoisonError, Weak};
use std::time::{Duration, Instant};

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

use crate::task::{self, Channel, Slot};

static TEMPORARY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static ASKED: Mutex<Weak<Channel>> = Mutex::new(Weak::new());
static KIN: LazyLock<Mutex<HashMap<u32, Kin>>> = LazyLock::new(Mutex::default);
static ENDING: AtomicBool = AtomicBool::new(false);
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

const GRACE: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq)]
pub enum Kin {
    Alone,
    Group,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "C" fn at_exit() {
    tidy();
}

fn tidy() {
    ENDING.store(true, Ordering::SeqCst);
    let started = Instant::now();
    let tell = |signal| {
        let kin = lock(&KIN);
        for (process, kin) in kin.iter() {
            crate::poll::signal(*process, *kin == Kin::Group, signal);
        }
        !kin.is_empty()
    };
    let mut left = tell(libc::SIGTERM);
    while left && started.elapsed() < GRACE {
        std::thread::sleep(Duration::from_millis(2));
        left = !lock(&KIN).is_empty();
    }
    if left {
        tell(libc::SIGKILL);
    }
    for path in std::mem::take(&mut *lock(&TEMPORARY)) {
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(path);
        } else {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn ready() {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // SAFETY: the function takes and returns nothing, and lives as long as the program.
        unsafe { libc::atexit(at_exit) };
        let wanted = [SIGINT, SIGTERM, SIGHUP]
            .into_iter()
            .filter(|signal| !ignored(*signal));
        let Ok(mut signals) = signal_hook::iterator::Signals::new(wanted) else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("khipu-signals".to_string())
            .spawn(move || signals.forever().for_each(heard));
    });
}

fn ignored(signal: i32) -> bool {
    // SAFETY: sigaction holds only integers, so all zeros is a valid value.
    let mut now: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: no new action is given, and the kernel writes the present one into the live local.
    let known = unsafe { libc::sigaction(signal, std::ptr::null(), &raw mut now) } == 0;
    known && now.sa_sigaction == libc::SIG_IGN
}

fn heard(signal: i32) {
    if told(signal) || crate::http::ends_on_signals() {
        return;
    }
    if signal == SIGINT && lock(&KIN).values().any(|kin| *kin == Kin::Alone) {
        INTERRUPTED.store(true, Ordering::SeqCst);
        return;
    }
    end_by(signal);
}

fn end_by(signal: i32) {
    tidy();
    let _ = signal_hook::low_level::emulate_default_handler(signal);
}

fn told(signal: i32) -> bool {
    let name = match signal {
        SIGINT => "interrupt",
        SIGTERM => "terminate",
        _ => return false,
    };
    let Some(channel) = lock(&ASKED).upgrade() else {
        return false;
    };
    let listens = task::open(&channel) && task::pending(&channel) == 0;
    if listens {
        task::deliver(&channel, Slot::Str(name.to_string()));
    }
    listens
}

#[must_use]
pub fn signals() -> Arc<Channel> {
    ready();
    let mut asked = lock(&ASKED);
    if let Some(channel) = asked.upgrade().filter(|channel| task::open(channel)) {
        return channel;
    }
    let channel = crate::feed::channel("the channel of signals");
    *asked = Arc::downgrade(&channel);
    channel
}

pub fn temporary(path: PathBuf) {
    ready();
    lock(&TEMPORARY).push(path);
}

pub fn born(kin: Option<Kin>, spawn: impl FnOnce() -> io::Result<Child>) -> io::Result<Child> {
    ready();
    let mut known = lock(&KIN);
    if ENDING.load(Ordering::SeqCst) {
        return Err(io::Error::other("this program is ending"));
    }
    let child = spawn()?;
    if let Some(kin) = kin {
        known.insert(child.id(), kin);
    }
    Ok(child)
}

pub fn buried(process: u32) {
    lock(&KIN).remove(&process);
}

pub fn back_from_terminal(interrupted: bool) {
    if INTERRUPTED.swap(false, Ordering::SeqCst) && interrupted {
        end_by(SIGINT);
    }
}
