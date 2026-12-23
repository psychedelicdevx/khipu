use std::hint::black_box;
use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).expect("a file to read");
    let turns = 20_000;
    let time = |threads: usize, work: fn(&str)| {
        let started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| (0..turns).for_each(|_| work(&path)));
            }
        });
        started.elapsed().as_nanos() as f64 / f64::from(turns) / 1e3
    };
    let ways: [(&str, fn(&str)); 2] = [
        ("read the file", |path| drop(black_box(std::fs::read(path)))),
        ("ask if it changed", |path| drop(black_box(std::fs::metadata(path)))),
    ];
    for threads in [1, 8] {
        for (what, work) in ways {
            let mut times: Vec<f64> = (0..9).map(|_| time(threads, work)).collect();
            times.sort_by(f64::total_cmp);
            println!("{threads} threads  {what:18} {:6.2} us ({:.2}-{:.2})", times[4], times[0], times[8]);
        }
    }
}
