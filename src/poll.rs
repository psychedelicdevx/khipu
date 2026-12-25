use std::io;
use std::os::fd::RawFd;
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
            let change = change(filter);
            // SAFETY: one change is read from a live local and no events are written.
            check(unsafe {
                libc::kevent(
                    self.0,
                    &raw const change,
                    1,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null(),
                )
            })?;
        }
        Ok(())
    }

    pub fn wait(&self, tokens: &mut Vec<u64>, timeout: Duration) -> io::Result<()> {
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
                self.0,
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
