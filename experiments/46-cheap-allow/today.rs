use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::time::Instant;

fn main() {
    let base = std::env::temp_dir().canonicalize().unwrap();
    let base = base.join(format!("khipu-today-{}", std::process::id()));
    let mut deep = base.clone();
    let mut files: Vec<(usize, PathBuf)> = Vec::new();
    for _ in 0..16 {
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("small.txt"), "served file\n").unwrap();
        files.push((deep.components().count(), deep.join("small.txt")));
        deep.push("next");
    }
    std::env::set_current_dir(&base).unwrap();
    let ask: [(&str, fn(&Path)); 4] = [
        ("canonicalize", |path| drop(black_box(path.canonicalize().unwrap()))),
        ("stat", |path| drop(black_box(path.metadata().unwrap()))),
        ("open, read, close", |path| drop(black_box(std::fs::read(path).unwrap()))),
        ("current_dir", |_| drop(black_box(std::env::current_dir().unwrap()))),
    ];
    for threads in [1, 8, 20] {
        for (depth, file) in [&files[0], &files[5], &files[15]] {
            for (name, call) in ask {
                let mut times: Vec<f64> = (0..9).map(|_| time(threads, || call(file))).collect();
                times.sort_by(f64::total_cmp);
                println!(
                    "{threads:2} threads, {depth:2} folders: {name:18} {:7.2} us  {:.2}-{:.2}",
                    times[4], times[0], times[8]
                );
            }
        }
    }
    std::fs::remove_dir_all(&base).unwrap();
}

fn time(threads: usize, call: impl Fn() + Sync) -> f64 {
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
