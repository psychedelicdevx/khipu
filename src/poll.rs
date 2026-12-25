use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::ffi::CString;
use std::fs::File;
use std::io;
#[cfg(target_os = "linux")]
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
#[cfg(target_os = "linux")]
use std::os::unix::ffi::OsStrExt;
#[cfg(target_os = "macos")]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MANY_FILES: libc::rlim_t = 10_240;

pub struct Poller(RawFd);

#[must_use]
pub fn processor_time() -> Duration {
    // SAFETY: rusage holds only integers, so all zeros is a valid value.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: the kernel writes one rusage into the live local.
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &raw mut usage) };
    let time = |spent: libc::timeval| {
        Duration::from_secs(spent.tv_sec as u64) + Duration::from_micros(spent.tv_usec as u64)
    };
    time(usage.ru_utime) + time(usage.ru_stime)
}

fn allow_many_files() {
    let mut most = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: the kernel writes one rlimit into the live local.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut most) } != 0 {
        return;
    }
    let wanted = most.rlim_max.min(MANY_FILES);
    if most.rlim_cur < wanted {
        most.rlim_cur = wanted;
        // SAFETY: the kernel reads one rlimit from the live local.
        unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const most) };
    }
}

fn check(result: libc::c_int) -> io::Result<libc::c_int> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

#[cfg(target_os = "macos")]
impl Poller {
    pub fn new() -> io::Result<Poller> {
        allow_many_files();
        // SAFETY: kqueue takes no arguments and returns a new descriptor or -1.
        check(unsafe { libc::kqueue() }).map(Poller)
    }

    pub fn arm_for(&self, fd: RawFd, token: u64, read: bool, write: bool) -> io::Result<()> {
        let change = |filter| libc::kevent {
            ident: fd as libc::uintptr_t,
            filter,
            flags: libc::EV_ADD | libc::EV_ONESHOT,
            fflags: 0,
            data: 0,
            udata: token as *mut libc::c_void,
        };
        let wanted = [(read, libc::EVFILT_READ), (write, libc::EVFILT_WRITE)];
        for (_, filter) in wanted.into_iter().filter(|(wanted, _)| *wanted) {
            change_queue(self.0, &change(filter))?;
        }
        Ok(())
    }

    pub fn wait(&self, tokens: &mut Vec<u64>, timeout: Duration) -> io::Result<()> {
        take_events(self.0, tokens, timeout)
    }
}

#[cfg(target_os = "macos")]
fn change_queue(queue: RawFd, change: &libc::kevent) -> io::Result<()> {
    // SAFETY: one change is read from a live reference and no events are written.
    check(unsafe {
        libc::kevent(
            queue,
            &raw const *change,
            1,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
        )
    })
    .map(drop)
}

#[cfg(target_os = "macos")]
fn take_events(queue: RawFd, tokens: &mut Vec<u64>, timeout: Duration) -> io::Result<()> {
    let empty = libc::kevent {
        ident: 0,
        filter: 0,
        flags: 0,
        fflags: 0,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    let mut events = [empty; 256];
    let wait = libc::timespec {
        tv_sec: timeout.as_secs() as libc::time_t,
        tv_nsec: libc::c_long::from(timeout.subsec_nanos()),
    };
    // SAFETY: the kernel writes at most events.len() entries into the local array.
    let found = unsafe {
        libc::kevent(
            queue,
            std::ptr::null(),
            0,
            events.as_mut_ptr(),
            events.len() as libc::c_int,
            &raw const wait,
        )
    };
    let found = match check(found) {
        Ok(found) => found as usize,
        Err(error) if error.kind() == io::ErrorKind::Interrupted => 0,
        Err(error) => return Err(error),
    };
    tokens.extend(events[..found].iter().map(|event| event.udata as u64));
    Ok(())
}

#[cfg(target_os = "linux")]
impl Poller {
    pub fn new() -> io::Result<Poller> {
        allow_many_files();
        // SAFETY: epoll_create1 takes a flag and returns a new descriptor or -1.
        check(unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) }).map(Poller)
    }

    pub fn arm_for(&self, fd: RawFd, token: u64, read: bool, write: bool) -> io::Result<()> {
        let reading = if read {
            libc::EPOLLIN | libc::EPOLLRDHUP
        } else {
            0
        };
        let writing = if write { libc::EPOLLOUT } else { 0 };
        let mut event = libc::epoll_event {
            events: (reading | writing | libc::EPOLLONESHOT) as u32,
            u64: token,
        };
        // SAFETY: the event is a live local that the kernel only reads.
        let modified =
            check(unsafe { libc::epoll_ctl(self.0, libc::EPOLL_CTL_MOD, fd, &mut event) });
        match modified {
            Err(error) if error.raw_os_error() == Some(libc::ENOENT) => {
                // SAFETY: as above, for a descriptor not yet registered.
                check(unsafe { libc::epoll_ctl(self.0, libc::EPOLL_CTL_ADD, fd, &mut event) })
                    .map(drop)
            }
            other => other.map(drop),
        }
    }

    pub fn wait(&self, tokens: &mut Vec<u64>, timeout: Duration) -> io::Result<()> {
        let mut events = [libc::epoll_event { events: 0, u64: 0 }; 256];
        // SAFETY: the kernel writes at most events.len() entries into the local array.
        let found = unsafe {
            libc::epoll_wait(
                self.0,
                events.as_mut_ptr(),
                events.len() as libc::c_int,
                timeout.as_millis().min(i32::MAX as u128) as libc::c_int,
            )
        };
        let found = match check(found) {
            Ok(found) => found as usize,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => 0,
            Err(error) => return Err(error),
        };
        tokens.extend(events[..found].iter().map(|event| event.u64));
        Ok(())
    }
}

impl Poller {
    pub fn arm(&self, fd: RawFd, token: u64) -> io::Result<()> {
        self.arm_for(fd, token, true, false)
    }
}

impl Drop for Poller {
    fn drop(&mut self) {
        // SAFETY: the descriptor is owned by this poller and closed once.
        unsafe { libc::close(self.0) };
    }
}

#[must_use]
pub fn writable(fd: RawFd, timeout: Duration) -> bool {
    ready(fd, false, true, timeout)
}

#[must_use]
pub fn readable(fd: RawFd, timeout: Duration) -> bool {
    ready(fd, true, false, timeout)
}

#[must_use]
pub fn ready(fd: RawFd, read: bool, write: bool, timeout: Duration) -> bool {
    let reading = if read { libc::POLLIN } else { 0 };
    let writing = if write { libc::POLLOUT } else { 0 };
    let mut wanted = libc::pollfd {
        fd,
        events: reading | writing,
        revents: 0,
    };
    let least = u128::from(!timeout.is_zero());
    let millis = timeout.as_millis().clamp(least, i32::MAX as u128) as libc::c_int;
    // SAFETY: one pollfd is passed from a live local.
    unsafe { libc::poll(&raw mut wanted, 1, millis) > 0 }
}

#[cfg(target_os = "macos")]
pub struct Notices {
    queue: OwnedFd,
    open: HashMap<PathBuf, (u64, File)>,
}

#[cfg(target_os = "macos")]
impl Notices {
    pub const OF_FILES: bool = true;
    const MOST: usize = 100;

    pub fn new() -> io::Result<Notices> {
        // SAFETY: kqueue takes no arguments and returns a new descriptor or -1.
        let queue = check(unsafe { libc::kqueue() })?;
        Ok(Notices {
            // SAFETY: the descriptor was just made and nothing else owns it.
            queue: unsafe { OwnedFd::from_raw_fd(queue) },
            open: HashMap::new(),
        })
    }

    pub fn listen<'a>(&mut self, places: impl Iterator<Item = (&'a Path, u64)>) -> (bool, bool) {
        let mut before = std::mem::take(&mut self.open);
        let (mut new, mut all) = (false, true);
        for (path, inode) in places {
            if self.open.len() >= Self::MOST {
                all = false;
                break;
            }
            let kept = before.remove(path).filter(|(known, _)| *known == inode);
            new |= kept.is_none();
            match kept.map_or_else(|| self.hear(path), |(_, file)| Ok(file)) {
                Ok(file) => {
                    self.open.insert(path.to_path_buf(), (inode, file));
                }
                Err(_) => all = false,
            }
        }
        (new, all)
    }

    fn hear(&self, path: &Path) -> io::Result<File> {
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_EVTONLY | libc::O_NONBLOCK)
            .open(path)?;
        let change = libc::kevent {
            ident: file.as_raw_fd() as libc::uintptr_t,
            filter: libc::EVFILT_VNODE,
            flags: libc::EV_ADD | libc::EV_CLEAR,
            fflags: libc::NOTE_WRITE
                | libc::NOTE_EXTEND
                | libc::NOTE_ATTRIB
                | libc::NOTE_DELETE
                | libc::NOTE_RENAME,
            data: 0,
            udata: std::ptr::null_mut(),
        };
        change_queue(self.queue.as_raw_fd(), &change)?;
        Ok(file)
    }

    #[must_use]
    pub fn wait(&self, within: Duration) -> bool {
        let mut tokens = Vec::new();
        take_events(self.queue.as_raw_fd(), &mut tokens, within).is_ok() && !tokens.is_empty()
    }
}

#[cfg(target_os = "linux")]
pub struct Notices {
    queue: File,
    known: HashMap<PathBuf, u64>,
}

#[cfg(target_os = "linux")]
impl Notices {
    pub const OF_FILES: bool = false;

    pub fn new() -> io::Result<Notices> {
        // SAFETY: inotify_init1 takes flags and returns a new descriptor or -1.
        let queue = check(unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) })?;
        Ok(Notices {
            // SAFETY: the descriptor was just made and nothing else owns it.
            queue: unsafe { File::from_raw_fd(queue) },
            known: HashMap::new(),
        })
    }

    pub fn listen<'a>(&mut self, places: impl Iterator<Item = (&'a Path, u64)>) -> (bool, bool) {
        let mut before = std::mem::take(&mut self.known);
        let (mut new, mut all) = (false, true);
        for (path, inode) in places {
            if before.remove(path) != Some(inode) && !self.known.contains_key(path) {
                new = true;
                if self.hear(path).is_err() {
                    all = false;
                    continue;
                }
            }
            self.known.insert(path.to_path_buf(), inode);
        }
        (new, all)
    }

    fn hear(&self, path: &Path) -> io::Result<()> {
        let path = CString::new(path.as_os_str().as_bytes())?;
        let events = libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MODIFY
            | libc::IN_ATTRIB
            | libc::IN_MOVED_FROM
            | libc::IN_MOVED_TO
            | libc::IN_MOVE_SELF
            | libc::IN_DELETE_SELF;
        // SAFETY: the path is a string with an end that lives through the call.
        check(unsafe { libc::inotify_add_watch(self.queue.as_raw_fd(), path.as_ptr(), events) })
            .map(drop)
    }

    #[must_use]
    pub fn wait(&self, within: Duration) -> bool {
        if !readable(self.queue.as_raw_fd(), within) {
            return false;
        }
        let mut events = [0; 4096];
        while (&self.queue).read(&mut events).is_ok_and(|read| read > 0) {}
        true
    }
}

#[must_use]
pub fn any(wanted: &[(RawFd, bool)], within: Option<Duration>) -> Vec<RawFd> {
    let mut wanted: Vec<libc::pollfd> = wanted
        .iter()
        .map(|&(fd, writes)| libc::pollfd {
            fd,
            events: if writes { libc::POLLOUT } else { libc::POLLIN },
            revents: 0,
        })
        .collect();
    let millis = within.map_or(-1, |within| {
        within.as_micros().div_ceil(1000).min(i32::MAX as u128) as libc::c_int
    });
    let count = wanted.len() as libc::nfds_t;
    // SAFETY: the kernel reads and writes exactly the entries of the live vector.
    unsafe { libc::poll(wanted.as_mut_ptr(), count, millis) };
    let ready = wanted.iter().filter(|wanted| wanted.revents != 0);
    ready.map(|wanted| wanted.fd).collect()
}

pub fn never_block(fd: RawFd) -> io::Result<()> {
    // SAFETY: fcntl reads and sets the flags of a descriptor and touches no memory.
    let flags = check(unsafe { libc::fcntl(fd, libc::F_GETFL) })?;
    // SAFETY: as above.
    check(unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) }).map(drop)
}

pub fn signal(process: u32, group: bool, signal: libc::c_int) {
    let Ok(process) = libc::pid_t::try_from(process) else {
        return;
    };
    // SAFETY: kill takes two numbers and touches no memory.
    unsafe { libc::kill(if group { -process } else { process }, signal) };
}

#[must_use]
pub fn has_ended(process: u32) -> bool {
    // SAFETY: siginfo_t holds only integers and pointers, so all zeros is a valid value.
    let mut found: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let how = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    // SAFETY: the kernel writes one siginfo_t into the live local.
    let result = unsafe { libc::waitid(libc::P_PID, process, &raw mut found, how) };
    result == 0 && found.si_signo == libc::SIGCHLD
}

#[cfg(target_os = "macos")]
pub fn ending_of(process: u32) -> io::Result<OwnedFd> {
    // SAFETY: kqueue takes no arguments and returns a new descriptor or -1.
    let queue = check(unsafe { libc::kqueue() })?;
    // SAFETY: the descriptor was just made and nothing else owns it.
    let queue = unsafe { OwnedFd::from_raw_fd(queue) };
    let change = libc::kevent {
        ident: process as libc::uintptr_t,
        filter: libc::EVFILT_PROC,
        flags: libc::EV_ADD | libc::EV_ONESHOT,
        fflags: libc::NOTE_EXIT,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    change_queue(queue.as_raw_fd(), &change)?;
    Ok(queue)
}

#[cfg(target_os = "linux")]
pub fn ending_of(process: u32) -> io::Result<OwnedFd> {
    // SAFETY: pidfd_open takes two numbers and returns a new descriptor or -1.
    let found = unsafe { libc::syscall(libc::SYS_pidfd_open, process, 0) };
    let found = check(found as libc::c_int)?;
    // SAFETY: the descriptor was just made and nothing else owns it.
    Ok(unsafe { OwnedFd::from_raw_fd(found) })
}
