use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{Change, Watcher};

const SOON: Duration = Duration::from_secs(10);

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("khipu-watch-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(path.join("deep/er")).unwrap();
    fs::write(path.join("deep/er/one.kp"), "1").unwrap();
    path
}

fn heard(watcher: &mut Watcher, at: &std::path::Path) -> Vec<(String, &'static str)> {
    let short = |change: Change| {
        let path = change.path.strip_prefix(at).unwrap();
        (path.display().to_string(), change.kind)
    };
    watcher.next(SOON).into_iter().map(short).collect()
}

fn follows(mut watcher: Watcher, at: &std::path::Path) {
    let one = at.join("deep/er/one.kp");
    fs::write(&one, "22").unwrap();
    assert_eq!(
        heard(&mut watcher, at),
        [("deep/er/one.kp".to_string(), "changed")]
    );
    fs::write(at.join("new"), "333").unwrap();
    fs::rename(at.join("new"), &one).unwrap();
    assert_eq!(
        heard(&mut watcher, at),
        [("deep/er/one.kp".to_string(), "changed")]
    );
    fs::write(&one, "4444").unwrap();
    assert_eq!(
        heard(&mut watcher, at),
        [("deep/er/one.kp".to_string(), "changed")]
    );
    fs::create_dir(at.join("deep/two")).unwrap();
    assert_eq!(
        heard(&mut watcher, at),
        [("deep/two".to_string(), "created")]
    );
    fs::write(at.join("deep/two/x"), "").unwrap();
    assert_eq!(
        heard(&mut watcher, at),
        [("deep/two/x".to_string(), "created")]
    );
    fs::remove_dir_all(at.join("deep/er")).unwrap();
    let mut gone = Vec::new();
    while gone.len() < 2 {
        gone.extend(heard(&mut watcher, at));
    }
    gone.sort();
    assert_eq!(
        gone,
        [
            ("deep/er".to_string(), "deleted"),
            ("deep/er/one.kp".to_string(), "deleted")
        ]
    );
    let started = Instant::now();
    assert!(watcher.next(Duration::from_millis(300)).is_empty());
    assert!(started.elapsed() >= Duration::from_millis(300));
    fs::remove_dir_all(at).unwrap();
}

#[test]
fn every_change_in_a_tree_is_heard_once() {
    let at = folder("tree");
    let watcher = Watcher::new(vec![at.clone()]);
    assert!(!watcher.asks);
    follows(watcher, &at);
}

#[test]
fn without_notices_of_the_system_the_tree_is_looked_at_again_and_again() {
    let at = folder("asks");
    let mut watcher = Watcher::new(vec![at.clone()]);
    watcher.notices = None;
    watcher.asks = true;
    follows(watcher, &at);
}

#[test]
fn a_single_file_is_heard_even_when_it_goes_and_comes_back() {
    let at = folder("file");
    let one = at.join("deep/er/one.kp");
    let mut watcher = Watcher::new(vec![one.clone(), at.join("later/two.kp")]);
    fs::write(at.join("deep/er/other"), "").unwrap();
    assert!(watcher.next(Duration::from_millis(300)).is_empty());
    fs::remove_file(&one).unwrap();
    assert_eq!(
        heard(&mut watcher, &at),
        [("deep/er/one.kp".to_string(), "deleted")]
    );
    fs::write(&one, "back").unwrap();
    assert_eq!(
        heard(&mut watcher, &at),
        [("deep/er/one.kp".to_string(), "created")]
    );
    fs::create_dir(at.join("later")).unwrap();
    fs::write(at.join("later/two.kp"), "2").unwrap();
    assert_eq!(
        heard(&mut watcher, &at),
        [("later/two.kp".to_string(), "created")]
    );
    fs::remove_dir_all(&at).unwrap();
}

#[test]
fn more_files_than_can_be_held_open_are_looked_at() {
    let at = folder("many");
    for n in 0..300 {
        fs::write(at.join(format!("deep/{n}")), "").unwrap();
    }
    let mut watcher = Watcher::new(vec![at.clone()]);
    fs::write(at.join("deep/299"), "x").unwrap();
    assert_eq!(
        heard(&mut watcher, &at),
        [("deep/299".to_string(), "changed")]
    );
    fs::remove_dir_all(&at).unwrap();
}
