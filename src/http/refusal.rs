use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

thread_local! {
    static REFUSED: RefCell<Option<(u16, String)>> = const { RefCell::new(None) };
    static UNTIL: Cell<Option<(Instant, Duration)>> = const { Cell::new(None) };
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) fn refuse(status: u16, message: String) -> String {
    REFUSED.replace(Some((status, message.clone())));
    message
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) fn refused(message: &str) -> Option<u16> {
    REFUSED
        .take()
        .filter(|(_, refused)| refused == message)
        .map(|(status, _)| status)
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) fn until(time: Option<Duration>) {
    UNTIL.set(time.map(|time| (Instant::now() + time, time)));
}

pub fn left() -> Option<Duration> {
    let (end, _) = UNTIL.get()?;
    Some(end.saturating_duration_since(Instant::now()))
}

pub fn late() -> Option<String> {
    let (_, time) = UNTIL.get()?;
    left()?.is_zero().then(|| {
        let seconds = time.as_secs_f64();
        refuse(
            504,
            format!("the request took longer than the {seconds} s its route allows"),
        )
    })
}
