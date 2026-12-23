use std::cell::RefCell;
use std::collections::HashMap;
use std::hint::black_box;
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

type Stamp = [i64; 7];
type Shared = HashMap<String, (Stamp, Instant, Arc<[u8]>)>;

static ALL: RwLock<Option<Shared>> = RwLock::new(None);
static ONE: Mutex<Option<Shared>> = Mutex::new(None);

thread_local! {
    static OWN: RefCell<HashMap<String, (Stamp, Instant, Rc<Vec<u8>>)>> = RefCell::default();
}

fn stamp(path: &str) -> Stamp {
    let seen = std::fs::metadata(path).unwrap();
    [
        seen.dev() as i64,
        seen.ino() as i64,
        seen.len() as i64,
        seen.mtime(),
        seen.mtime_nsec(),
        seen.ctime(),
        seen.ctime_nsec(),
    ]
}

fn read(path: &str) -> Rc<Vec<u8>> {
    Rc::new(std::fs::read(path).unwrap())
}

fn ask(path: &str) -> Rc<Vec<u8>> {
    black_box(stamp(path));
    Rc::default()
}

fn own(path: &str) -> Rc<Vec<u8>> {
    OWN.with_borrow_mut(|table| {
        if let Some((seen, at, contents)) = table.get(path)
            && at.elapsed().as_secs() < 1000
            && *seen == stamp(path)
        {
            return Rc::clone(contents);
        }
        let contents = read(path);
        table.insert(path.into(), (stamp(path), Instant::now(), Rc::clone(&contents)));
        contents
    })
}

fn found(table: Option<&Shared>, path: &str) -> Option<(Stamp, Arc<[u8]>)> {
    let (seen, at, contents) = table?.get(path)?;
    (at.elapsed().as_secs() < 1000).then(|| (*seen, Arc::clone(contents)))
}

fn checked(found: Option<(Stamp, Arc<[u8]>)>, path: &str) -> Option<Rc<Vec<u8>>> {
    let (seen, contents) = found?;
    (seen == stamp(path)).then(|| Rc::new(contents.to_vec()))
}

fn many_readers(path: &str) -> Rc<Vec<u8>> {
    let kept = found(ALL.read().unwrap().as_ref(), path);
    checked(kept, path).unwrap_or_else(|| {
        let contents = read(path);
        let entry = (stamp(path), Instant::now(), Arc::from(contents.as_slice()));
        ALL.write().unwrap().get_or_insert_default().insert(path.into(), entry);
        contents
    })
}

fn one_lock(path: &str) -> Rc<Vec<u8>> {
    let kept = found(ONE.lock().unwrap().as_ref(), path);
    checked(kept, path).unwrap_or_else(|| {
        let contents = read(path);
        let entry = (stamp(path), Instant::now(), Arc::from(contents.as_slice()));
        ONE.lock().unwrap().get_or_insert_default().insert(path.into(), entry);
        contents
    })
}

fn main() {
    let path = std::env::args().nth(1).expect("a file to read");
    let turns = 10_000;
    let time = |threads: usize, work: fn(&str) -> Rc<Vec<u8>>| {
        let started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| (0..turns).for_each(|_| drop(black_box(work(&path)))));
            }
        });
        started.elapsed().as_nanos() as f64 / f64::from(turns) / 1e3
    };
    let ways: [(&str, fn(&str) -> Rc<Vec<u8>>); 5] = [
        ("read the file", read),
        ("only ask", ask),
        ("own table", own),
        ("shared, many readers", many_readers),
        ("shared, one lock", one_lock),
    ];
    println!("{} bytes", read(&path).len());
    for threads in [1, 8, 20] {
        let mut times = vec![Vec::new(); ways.len()];
        for _ in 0..9 {
            for (at, (_, work)) in ways.iter().enumerate() {
                times[at].push(time(threads, *work));
            }
        }
        for ((what, _), mut times) in ways.iter().zip(times) {
            times.sort_by(f64::total_cmp);
            println!("{threads:2} threads  {what:21} {:6.2} us ({:.2}-{:.2})", times[4], times[0], times[8]);
        }
    }
}
