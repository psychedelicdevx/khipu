use std::fs::{self, File, OpenOptions, Permissions};
use std::os::unix::fs::{FileExt, PermissionsExt, symlink};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Barrier, Mutex};
use std::time::{Duration, SystemTime};

use super::{KEPT, LARGEST, QUIET, TOTAL, TRUSTED, cost, read};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("khipu-kept-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn wait_until_quiet() {
    std::thread::sleep(QUIET + Duration::from_millis(5));
}

fn kept_again(path: &str) -> bool {
    Rc::ptr_eq(&read(path).unwrap(), &read(path).unwrap())
}

fn change(paths: &[String], mut dice: impl FnMut(usize) -> usize) -> String {
    let (at, other) = (dice(paths.len()), dice(paths.len()));
    let (path, other) = (&paths[at], &paths[other]);
    let letter = b'a' + dice(26) as u8;
    let what = dice(14);
    let result = match what {
        0..=2 => OpenOptions::new()
            .write(true)
            .open(path)
            .and_then(|file| file.write_all_at(&[letter], 0)),
        3 => fs::write(path, vec![letter; dice(40)]),
        4 => fs::write(path, vec![letter; LARGEST - 1 + dice(3)]),
        5 => OpenOptions::new()
            .write(true)
            .open(path)
            .and_then(|file| file.set_len(dice(50) as u64)),
        6 => fs::remove_file(path),
        7 => fs::rename(other, path),
        8 => fs::remove_file(path).and_then(|()| symlink(other, path)),
        9 => fs::remove_file(path).and_then(|()| fs::create_dir(path)),
        10 => fs::remove_dir(path),
        11 => fs::set_permissions(path, Permissions::from_mode(0o000)),
        12 => fs::set_permissions(path, Permissions::from_mode(0o644)),
        _ => File::open(path).and_then(|file| {
            let before = file.metadata()?.modified()?;
            fs::write(path, [letter; 20])?;
            file.set_modified(before)
        }),
    };
    format!("{what} on {path} and {other}: {result:?}")
}

#[test]
fn a_kept_file_answers_as_the_system_does_after_every_change() {
    let folder = folder("changes");
    let paths: Vec<String> = ["a", "b", "c", "d"]
        .map(|name| folder.join(name).display().to_string())
        .into();
    for path in &paths {
        fs::write(path, "first").unwrap();
    }
    let (start, end) = (Barrier::new(5), Barrier::new(5));
    let done = AtomicBool::new(false);
    let used = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    let mut log = Vec::new();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    start.wait();
                    if done.load(Ordering::SeqCst) {
                        return;
                    }
                    for path in &paths {
                        let (first, second) = (read(path), read(path));
                        if let (Ok(first), Ok(second)) = (&first, &second) {
                            used.fetch_add(
                                usize::from(Rc::ptr_eq(first, second)),
                                Ordering::SeqCst,
                            );
                        }
                        let plain = fs::read(path).map_err(|error| error.to_string());
                        for kept in [first, second] {
                            let kept = kept.map(|c| c.to_vec()).map_err(|error| error.to_string());
                            if kept != plain {
                                wrong.lock().unwrap().push(path.clone());
                            }
                        }
                    }
                    end.wait();
                }
            });
        }
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..600 {
            log.push(change(&paths, |sides| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 20) as usize % sides
            }));
            if seed.is_multiple_of(3) {
                wait_until_quiet();
            }
            start.wait();
            end.wait();
            if !wrong.lock().unwrap().is_empty() {
                break;
            }
        }
        done.store(true, Ordering::SeqCst);
        start.wait();
    });
    for path in &paths {
        let _ = fs::set_permissions(path, Permissions::from_mode(0o755));
    }
    let last = &log[log.len().saturating_sub(5)..];
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{wrong:?} after {last:#?}");
    let used = used.into_inner();
    assert!(used > 100, "a kept file was used only {used} times");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_reader_never_sees_less_than_what_was_written_before_it_asked() {
    let folder = folder("order");
    let path = folder.join("n").display().to_string();
    fs::write(&path, [0]).unwrap();
    let written = AtomicU8::new(0);
    let used = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let mut last = Rc::default();
                loop {
                    let least = written.load(Ordering::SeqCst);
                    if least == u8::MAX {
                        return;
                    }
                    let seen = read(&path).unwrap();
                    assert!(seen[0] >= least, "{} after {least}", seen[0]);
                    used.fetch_add(usize::from(Rc::ptr_eq(&seen, &last)), Ordering::SeqCst);
                    last = seen;
                }
            });
        }
        let file = OpenOptions::new().write(true).open(&path).unwrap();
        for n in 1..=u8::MAX {
            file.write_all_at(&[n], 0).unwrap();
            written.store(n, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(u64::from(n) * 7 % 30));
        }
    });
    assert!(used.into_inner() > 100);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn only_small_quiet_files_are_kept_and_for_a_second() {
    let folder = folder("which");
    let file = |name: &str, contents: &[u8]| {
        let path = folder.join(name).display().to_string();
        fs::write(&path, contents).unwrap();
        path
    };
    let small = file("small", b"small");
    assert!(!kept_again(&small), "it was written just now");
    let (empty, large) = (file("empty", b""), file("large", &vec![1; LARGEST + 1]));
    let ahead = file("ahead", b"ahead");
    let later = SystemTime::now() + Duration::from_secs(60);
    File::options()
        .write(true)
        .open(&ahead)
        .unwrap()
        .set_modified(later)
        .unwrap();
    wait_until_quiet();
    let first = read(&small).unwrap();
    assert!(kept_again(&small));
    for path in [&empty, &large, &ahead] {
        assert!(!kept_again(path), "{path}");
    }
    std::thread::sleep(TRUSTED);
    assert!(!Rc::ptr_eq(&first, &read(&small).unwrap()));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_thread_keeps_no_more_than_its_limit() {
    let folder = folder("limit");
    let paths: Vec<String> = (0..50)
        .map(|n| folder.join(n.to_string()).display().to_string())
        .collect();
    for path in &paths {
        fs::write(path, vec![7; LARGEST]).unwrap();
    }
    wait_until_quiet();
    for path in paths.iter().chain(&paths[..3]) {
        read(path).unwrap();
        KEPT.with_borrow(|kept| {
            let size: usize = kept.files.iter().map(|(p, e)| cost(p, e)).sum();
            assert_eq!(size, kept.size);
            assert!(size <= TOTAL && kept.files.contains_key(path));
        });
    }
    fs::remove_dir_all(folder).unwrap();
}
