use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::poll::Notices;

const SETTLE: Duration = Duration::from_millis(20);
const PAUSE: Duration = Duration::from_millis(250);
const TRIES: usize = 10;

#[derive(Debug, PartialEq)]
pub struct Change {
    pub path: PathBuf,
    pub kind: &'static str,
}

#[derive(PartialEq)]
struct Stamp {
    folder: bool,
    inode: u64,
    mode: u32,
    size: u64,
    modified: (i64, i64),
}

impl Stamp {
    fn of(found: &Metadata) -> Stamp {
        Stamp {
            folder: found.is_dir(),
            inode: found.ino(),
            mode: found.mode(),
            size: found.len(),
            modified: (found.mtime(), found.mtime_nsec()),
        }
    }
}

type Seen = BTreeMap<PathBuf, Stamp>;

pub struct Watcher {
    roots: Vec<PathBuf>,
    seen: Seen,
    notices: Option<Notices>,
    asks: bool,
    pause: Duration,
}

impl Watcher {
    #[must_use]
    pub fn new(roots: Vec<PathBuf>) -> Watcher {
        let mut watcher = Watcher {
            roots,
            seen: Seen::new(),
            notices: Notices::new().ok(),
            asks: true,
            pause: PAUSE,
        };
        watcher.seen = watcher.look();
        watcher
    }

    pub fn next(&mut self, within: Duration) -> Vec<Change> {
        let started = Instant::now();
        loop {
            let left = within.saturating_sub(started.elapsed());
            if self.wait(left) {
                std::thread::sleep(SETTLE);
                let now = self.look();
                let changes = difference(&self.seen, &now);
                self.seen = now;
                if !changes.is_empty() {
                    return changes;
                }
            }
            if started.elapsed() >= within {
                return Vec::new();
            }
        }
    }

    fn wait(&self, within: Duration) -> bool {
        let nap = if self.asks {
            within.min(self.pause)
        } else {
            within
        };
        let told = match &self.notices {
            Some(notices) => notices.wait(nap),
            None => {
                std::thread::sleep(nap);
                false
            }
        };
        told || self.asks
    }

    fn look(&mut self) -> Seen {
        for _ in 1..TRIES {
            let started = Instant::now();
            let seen = scan(&self.roots);
            self.pause = PAUSE.max(started.elapsed() * 10);
            if !self.listen(&seen) {
                return seen;
            }
        }
        scan(&self.roots)
    }

    fn listen(&mut self, seen: &Seen) -> bool {
        self.asks = true;
        let Some(notices) = &mut self.notices else {
            return false;
        };
        let around = self
            .roots
            .iter()
            .filter(|root| seen.get(*root).is_none_or(|stamp| !stamp.folder))
            .map(|root| match root.parent() {
                Some(folder) if !folder.as_os_str().is_empty() => folder.to_path_buf(),
                _ => PathBuf::from("."),
            });
        let around: Vec<(PathBuf, u64)> = around
            .map(|folder| {
                let inode = folder.metadata().map_or(0, |found| found.ino());
                (folder, inode)
            })
            .collect();
        let inside = |folders: bool| {
            seen.iter()
                .filter(move |(_, stamp)| stamp.folder == folders)
                .map(|(path, stamp)| (path.as_path(), stamp.inode))
        };
        let around = around.iter().map(|(path, inode)| (path.as_path(), *inode));
        let folders = around.chain(inside(true));
        let (new, all) = if Notices::OF_FILES {
            notices.listen(folders.chain(inside(false)))
        } else {
            notices.listen(folders)
        };
        self.asks = !all;
        new
    }
}

fn scan(roots: &[PathBuf]) -> Seen {
    let mut seen = Seen::new();
    let mut left = Vec::new();
    for root in roots {
        if let Ok(found) = root.metadata() {
            if found.is_dir() {
                left.push(root.clone());
            }
            seen.insert(root.clone(), Stamp::of(&found));
        }
    }
    while let Some(folder) = left.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            if let Ok(found) = entry.metadata() {
                if found.is_dir() {
                    left.push(entry.path());
                }
                seen.insert(entry.path(), Stamp::of(&found));
            }
        }
    }
    seen
}

fn difference(before: &Seen, now: &Seen) -> Vec<Change> {
    let change = |path: &Path, kind| Change {
        path: path.to_path_buf(),
        kind,
    };
    let new = now
        .iter()
        .filter_map(|(path, stamp)| match before.get(path) {
            None => Some(change(path, "created")),
            Some(old) if old != stamp && !(old.folder && stamp.folder) => {
                Some(change(path, "changed"))
            }
            Some(_) => None,
        });
    let gone = before.keys().filter(|path| !now.contains_key(*path));
    let mut changes: Vec<Change> = new.collect();
    changes.extend(gone.map(|path| change(path, "deleted")));
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes
}

#[cfg(test)]
mod tests;
