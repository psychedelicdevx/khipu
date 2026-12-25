use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

const LARGEST: usize = 64 * 1024;
const TOTAL: usize = 768 * 1024;
const OVERHEAD: usize = 256;
const TRUSTED: Duration = Duration::from_secs(1);
const QUIET: Duration = if cfg!(test) {
    Duration::from_millis(20)
} else {
    Duration::from_secs(3)
};

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

#[derive(Default)]
struct Kept {
    files: HashMap<String, Entry>,
    size: usize,
}

struct Entry {
    read: Instant,
    held: Held,
}

enum Held {
    Contents(Stamp, Rc<Vec<u8>>),
    TooLarge,
}

#[derive(PartialEq)]
struct Stamp {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Stamp {
    fn of(file: &Metadata) -> Stamp {
        Stamp {
            device: file.dev(),
            inode: file.ino(),
            size: file.len(),
            modified: (file.mtime(), file.mtime_nsec()),
            changed: (file.ctime(), file.ctime_nsec()),
        }
    }

    fn quiet_at(&self, now: SystemTime) -> bool {
        let (seconds, nanos) = self.modified.max(self.changed);
        let quiet = || {
            let last = Duration::new(seconds.try_into().ok()?, nanos.try_into().ok()?);
            let now = now.duration_since(SystemTime::UNIX_EPOCH).ok()?;
            now.checked_sub(last)
        };
        quiet().is_some_and(|quiet| quiet >= QUIET)
    }
}

pub fn read(path: &str) -> io::Result<Rc<Vec<u8>>> {
    KEPT.with_borrow_mut(|kept| {
        let entry = kept.files.get(path);
        match entry.filter(|entry| entry.read.elapsed() < TRUSTED) {
            Some(Entry {
                held: Held::TooLarge,
                ..
            }) => return std::fs::read(path).map(Rc::new),
            Some(Entry {
                held: Held::Contents(stamp, contents),
                ..
            }) if std::fs::metadata(path).is_ok_and(|now| Stamp::of(&now) == *stamp) => {
                return Ok(Rc::clone(contents));
            }
            _ => kept.forget(path),
        }
        kept.read(path)
    })
}

pub fn forget_all() {
    KEPT.with_borrow_mut(|kept| *kept = Kept::default());
}

impl Kept {
    fn read(&mut self, path: &str) -> io::Result<Rc<Vec<u8>>> {
        let (now, read) = (clock_of_files(), Instant::now());
        let mut file = File::open(path)?;
        let about = file.metadata()?;
        if about.len() > LARGEST as u64 {
            let mut contents = Vec::new();
            file.read_to_end(&mut contents)?;
            let held = Held::TooLarge;
            self.keep(path, Entry { read, held });
            return Ok(Rc::new(contents));
        }
        let contents = Rc::new(whole(file, about.len() as usize)?);
        let stamp = Stamp::of(&about);
        if about.is_file()
            && !contents.is_empty()
            && about.len() == contents.len() as u64
            && stamp.quiet_at(now)
        {
            let held = Held::Contents(stamp, Rc::clone(&contents));
            self.keep(path, Entry { read, held });
        }
        Ok(contents)
    }

    fn keep(&mut self, path: &str, entry: Entry) {
        let cost = cost(path, &entry);
        if self.size + cost > TOTAL {
            *self = Kept::default();
        }
        self.size += cost;
        self.files.insert(path.to_string(), entry);
    }

    fn forget(&mut self, path: &str) {
        if let Some(entry) = self.files.remove(path) {
            self.size -= cost(path, &entry);
        }
    }
}

fn whole(mut file: File, size: usize) -> io::Result<Vec<u8>> {
    let mut contents = vec![0; size];
    let filled = match file.read(&mut contents) {
        Err(error) if error.kind() == io::ErrorKind::Interrupted => 0,
        result => result?,
    };
    contents.truncate(filled);
    file.take(u64::MAX).read_to_end(&mut contents)?;
    Ok(contents)
}

#[cfg(target_os = "linux")]
fn clock_of_files() -> SystemTime {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is a timespec of this function, which the call only writes to.
    let failed = unsafe { libc::clock_gettime(libc::CLOCK_REALTIME_COARSE, &mut now) };
    match (failed, now.tv_sec.try_into(), now.tv_nsec.try_into()) {
        (0, Ok(seconds), Ok(nanos)) => SystemTime::UNIX_EPOCH + Duration::new(seconds, nanos),
        _ => SystemTime::UNIX_EPOCH,
    }
}

#[cfg(not(target_os = "linux"))]
fn clock_of_files() -> SystemTime {
    SystemTime::now()
}

fn cost(path: &str, entry: &Entry) -> usize {
    let held = match &entry.held {
        Held::Contents(_, contents) => contents.capacity(),
        Held::TooLarge => 0,
    };
    OVERHEAD + path.len() + held
}

#[cfg(test)]
mod tests;
