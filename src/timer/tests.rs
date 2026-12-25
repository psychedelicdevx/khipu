use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Timer, Timers};
use crate::testing::{boolean, error, number, run};

#[test]
fn ten_thousand_tasks_sleep_at_once() {
    let started = Instant::now();
    let woken = number(
        "let done = channel()\nfn nap() {\n    Time.sleep(1)\n    send(done, 1)\n}\nfor _ in range(10000) {\n    spawn(nap)\n}\nlet total = 0\nfor _ in range(10000) {\n    total = total + receive(done)\n}\ntotal",
    );
    assert_eq!(woken, 10_000.0);
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert!(
        started.elapsed() < Duration::from_secs(100),
        "they slept in turn"
    );
}

#[test]
fn sleeping_nowhere_near_a_task_just_waits() {
    let started = Instant::now();
    run("Time.sleep(0.1)\nTime.sleep(0)").unwrap();
    assert!(started.elapsed() >= Duration::from_millis(100));
}

#[test]
fn a_program_that_waits_for_a_sleeping_task_is_no_deadlock() {
    assert_eq!(
        number(
            "let ch = channel()\nspawn(fn() {\n    Time.sleep(0.1)\n    send(ch, 7)\n})\nreceive(ch)"
        ),
        7.0
    );
}

#[test]
fn a_task_still_asleep_when_the_program_ends_is_named_as_running() {
    run("fn nap() {\n    Time.sleep(60)\n}\nspawn(nap)").unwrap();
    assert_eq!(
        crate::task::unfinished(Duration::from_millis(50)).running,
        [std::sync::Arc::from("nap")]
    );
}

#[test]
fn a_length_that_cannot_be_waited_for_is_an_error() {
    for (call, message) in [
        (
            "Time.sleep(-1)",
            "Time.sleep needs 0 to 10000000000 seconds, got -1",
        ),
        (
            "Time.sleep(100000000000)",
            "Time.sleep needs 0 to 10000000000 seconds, got 100000000000",
        ),
        (
            "Time.after(-0.5)",
            "Time.after needs 0 to 10000000000 seconds, got -0.5",
        ),
        (
            "Time.every(0)",
            "Time.every needs 0.001 to 10000000000 seconds, got 0",
        ),
    ] {
        let wrong = error(&format!("let a = 1\n{call}"));
        assert_eq!((wrong.message.as_str(), wrong.line), (message, 2));
    }
}

#[test]
fn after_gives_one_value_and_closes() {
    assert!(boolean(
        "let late = Time.after(0.05)\nreceive(late) == 1 && receive(late) == none && receive(late) == none"
    ));
}

#[test]
fn select_gives_up_after_a_while() {
    assert_eq!(
        number(
            "let never = channel()\nlet got = 0\nselect {\n    receive(never) => got = 1\n    receive(Time.after(0.05)) => got = 2\n}\ngot"
        ),
        2.0
    );
}

#[test]
fn every_keeps_the_beat_and_skips_what_nobody_took() {
    assert!(boolean(
        "let beat = Time.every(0.02)\nlet first = receive(beat)\nTime.sleep(0.3)\nlet kept = receive(beat)\nlet next = receive(beat)\nfirst == 1 && kept >= 2 && kept < next && next >= 10"
    ));
}

#[test]
fn a_timer_can_be_closed_and_not_sent_to() {
    assert!(boolean(
        "let beat = Time.every(0.01)\nreceive(beat)\nclose(beat)\nlet left = receive(beat)\nleft == none || receive(beat) == none"
    ));
    assert_eq!(
        error("send(Time.every(1), 2)").message,
        "a timer cannot be sent values"
    );
    assert_eq!(
        error("close(Time.every(1), 1001)").message,
        "close on a channel takes no code or reason"
    );
}

#[test]
fn timers_nobody_listens_to_are_forgotten() {
    let timers = Timers::default();
    for _ in 0..5000 {
        let channel = crate::task::endpoint(|_| Arc::new(super::Clockwork));
        timers.add(Timer {
            due: Instant::now(),
            began: Instant::now(),
            every: None,
            tick: 1.0,
            channel: Arc::downgrade(&channel),
        });
    }
    assert!(timers.waiting.lock().unwrap().0.len() <= super::ROOM);
}
