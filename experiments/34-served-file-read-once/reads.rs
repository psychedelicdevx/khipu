use std::fs::File;
use std::hint::black_box;
use std::io::Read;
use std::time::Instant;

fn plain(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

fn finish(mut file: File, mut contents: Vec<u8>) -> Vec<u8> {
    let filled = file.read(&mut contents).unwrap();
    contents.truncate(filled);
    file.take(u64::MAX).read_to_end(&mut contents).unwrap();
    contents
}

fn filled_with_zeros(path: &str) -> Vec<u8> {
    let file = File::open(path).unwrap();
    let size = file.metadata().unwrap().len() as usize;
    let mut contents = Vec::with_capacity(size);
    contents.resize(size, 0);
    finish(file, contents)
}

fn zeros_from_the_system(path: &str) -> Vec<u8> {
    let file = File::open(path).unwrap();
    let size = file.metadata().unwrap().len() as usize;
    finish(file, vec![0; size])
}

fn growing(path: &str) -> Vec<u8> {
    let file = File::open(path).unwrap();
    let size = file.metadata().unwrap().len() as usize;
    let mut contents = Vec::with_capacity(size);
    file.take(u64::MAX).read_to_end(&mut contents).unwrap();
    contents
}

fn asked_twice(path: &str) -> Vec<u8> {
    let mut file = File::open(path).unwrap();
    black_box(file.metadata().unwrap());
    let mut contents = Vec::new();
    file.read_to_end(&mut contents).unwrap();
    contents
}

fn main() {
    let ways: [(&str, fn(&str) -> Vec<u8>); 5] = [
        ("std::fs::read", plain),
        ("filled with zeros", filled_with_zeros),
        ("zeros from the system", zeros_from_the_system),
        ("growing reads", growing),
        ("asked twice", asked_twice),
    ];
    for size in [12, 60_000, 65_537, 1 << 20, 8 << 20] {
        let path = std::env::temp_dir().join(format!("reads-{}", std::process::id())).display().to_string();
        std::fs::write(&path, vec![7; size]).unwrap();
        let turns = (40_000_000 / (size + 8_000)).max(4);
        for threads in [1, 8] {
            let mut times = vec![Vec::new(); ways.len()];
            for _ in 0..9 {
                for (at, (_, work)) in ways.iter().enumerate() {
                    let started = Instant::now();
                    std::thread::scope(|scope| {
                        for _ in 0..threads {
                            scope.spawn(|| (0..turns).for_each(|_| drop(black_box(work(&path)))));
                        }
                    });
                    times[at].push(started.elapsed().as_nanos() as f64 / turns as f64 / 1e3);
                }
            }
            for ((what, _), mut times) in ways.iter().zip(times) {
                times.sort_by(f64::total_cmp);
                println!("{size:8} bytes {threads} threads  {what:21} {:8.2} us ({:.2}-{:.2})", times[4], times[0], times[8]);
            }
        }
        std::fs::remove_file(&path).unwrap();
    }
}
