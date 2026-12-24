use std::rc::Rc;
use std::sync::{Arc, Barrier};
use std::time::Instant;

const TURNS: usize = 5_000_000;

fn read<P: Clone>(table: &[P], seed: usize) -> f64 {
    let mut at = seed;
    let start = Instant::now();
    for _ in 0..TURNS {
        at = (at * 1_103_515_245 + 12345) & 0x7fff_ffff;
        std::hint::black_box(table[(at >> 8) % table.len()].clone());
    }
    start.elapsed().as_secs_f64() * 1e9 / TURNS as f64
}

fn main() {
    println!("ns for one copy and one drop, slowest thread");
    for rows in [1, 400, 10_000] {
        for threads in [1, 4, 10] {
            let shared: Arc<Vec<Arc<u64>>> = Arc::new((0..rows).map(Arc::new).collect());
            let gate = Arc::new(Barrier::new(threads));
            let run = |own: bool| {
                (0..threads)
                    .map(|seed| {
                        let (shared, gate) = (Arc::clone(&shared), Arc::clone(&gate));
                        std::thread::spawn(move || {
                            let copy: Vec<Rc<u64>> = (0..rows).map(Rc::new).collect();
                            gate.wait();
                            if own { read(&copy, seed + 1) } else { read(&shared, seed + 1) }
                        })
                    })
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(|thread| thread.join().unwrap())
                    .fold(0.0, f64::max)
            };
            let median = |own: bool| {
                let mut times: Vec<f64> = (0..5).map(|_| run(own)).collect();
                times.sort_by(f64::total_cmp);
                (times[2], times[0], times[4])
            };
            let (own, atomic) = (median(true), median(false));
            println!(
                "{rows:6} rows {threads:2} threads: own copy {:.1} ({:.1}-{:.1}), one copy with an atomic count {:.1} ({:.1}-{:.1})",
                own.0, own.1, own.2, atomic.0, atomic.1, atomic.2
            );
        }
    }
}
