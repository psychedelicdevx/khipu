use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::hint::black_box;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd};
use std::sync::Barrier;
use std::time::Instant;

unsafe extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn fcntl(file: c_int, what: c_int, ...) -> c_int;
    fn fstatat(at: c_int, path: *const c_char, to: *mut c_void, flags: c_int) -> c_int;
    fn getattrlist(path: *const c_char, list: *const c_void, to: *mut c_void, size: usize, options: c_uint) -> c_int;
}

const HERE: c_int = -2;
const NO_LINKS: c_int = 0x2000_0000;
const F_GETPATH: c_int = 50;
const AT_NO_LINKS: c_int = 0x800;

fn look(path: &CStr, flags: c_int) {
    let mut about = [0u64; 64];
    assert_eq!(unsafe { fstatat(HERE, path.as_ptr(), about.as_mut_ptr().cast(), flags) }, 0);
    black_box(about);
}

fn look_and_say(path: &CStr) {
    let list: [u32; 6] = [5, 0x0800_0000 | 0x2 | 0x400 | 0x800 | 0x0200_0000, 0, 0, 0x200, 0];
    let mut about = [0u64; 200];
    assert_eq!(unsafe { getattrlist(path.as_ptr(), list.as_ptr().cast(), about.as_mut_ptr().cast(), 1600, 0x800) }, 0);
    black_box(about);
}

fn read(path: &CStr, flags: c_int, ask: bool) {
    let file = unsafe { open(path.as_ptr(), flags) };
    assert!(file >= 0);
    let mut file = unsafe { std::fs::File::from_raw_fd(file) };
    if ask {
        where_is(file.as_raw_fd());
    }
    black_box(file.metadata().unwrap().len());
    let mut contents = Vec::with_capacity(12);
    file.read_to_end(&mut contents).unwrap();
    black_box(contents);
}

fn where_is(file: c_int) {
    let mut path = [0u8; 1024];
    assert_eq!(unsafe { fcntl(file, F_GETPATH, path.as_mut_ptr()) }, 0);
    black_box(path);
}

fn main() {
    let base = std::env::temp_dir().canonicalize().unwrap();
    let base = base.join(format!("khipu-ways-{}", std::process::id()));
    let deep = base.join("1/2/3/4/5");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("small.txt"), "served file\n").unwrap();
    std::env::set_current_dir(&base).unwrap();
    let whole = CString::new(deep.join("small.txt").to_str().unwrap()).unwrap();
    let short = c"1/2/3/4/5/small.txt";
    let folder = std::fs::File::open(".").unwrap();
    let ways: Vec<(&str, Box<dyn Fn() + Sync>)> = vec![
        ("stat", Box::new(|| look(&whole, 0))),
        ("stat, no links", Box::new(|| look(&whole, AT_NO_LINKS))),
        ("stat, no links, relative", Box::new(|| look(short, AT_NO_LINKS))),
        ("getattrlist with the path, no links", Box::new(|| look_and_say(&whole))),
        ("the same, relative", Box::new(|| look_and_say(short))),
        ("where the kept folder is", Box::new(|| where_is(folder.as_raw_fd()))),
        ("read", Box::new(|| read(&whole, 0, false))),
        ("read, no links", Box::new(|| read(&whole, NO_LINKS, false))),
        ("read, no links, ask where it is", Box::new(|| read(&whole, NO_LINKS, true))),
        ("canonicalize, then read", Box::new(|| {
            black_box(deep.join("small.txt").canonicalize().unwrap());
            read(&whole, 0, false);
        })),
    ];
    for threads in [1, 8, 20] {
        let mut taken = vec![Vec::new(); ways.len()];
        for _ in 0..9 {
            for (at, (_, way)) in ways.iter().enumerate() {
                taken[at].push(time(threads, way));
            }
        }
        for ((name, _), times) in ways.iter().zip(&mut taken) {
            times.sort_by(f64::total_cmp);
            println!("{threads:2} threads  {name:36} {:7.2} us  {:.2}-{:.2}", times[4], times[0], times[8]);
        }
    }
    std::fs::remove_dir_all(&base).unwrap();
}

fn time(threads: usize, call: &(dyn Fn() + Sync)) -> f64 {
    const TURNS: usize = 2_000;
    let ready = Barrier::new(threads + 1);
    let mut start = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                ready.wait();
                for _ in 0..TURNS {
                    call();
                }
            });
        }
        ready.wait();
        start = Instant::now();
    });
    start.elapsed().as_secs_f64() * 1e6 / TURNS as f64
}
