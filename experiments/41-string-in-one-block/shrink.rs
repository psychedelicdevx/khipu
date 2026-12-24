use std::hint::black_box;
use std::time::Instant;

unsafe extern "C" {
    fn malloc_size(block: *const f64) -> usize;
}

fn filled(len: usize) -> Vec<f64> {
    let mut items = Vec::new();
    for at in 0..len {
        items.push(black_box(at as f64));
    }
    items
}

fn exact(items: &Vec<f64>) -> Vec<f64> {
    let mut own = Vec::with_capacity(items.len());
    own.extend_from_slice(items);
    own
}

fn held(items: &Vec<f64>) -> usize {
    unsafe { malloc_size(items.as_ptr()) }
}

const LISTS: usize = 2000;

fn timed(work: impl FnOnce()) -> f64 {
    let start = Instant::now();
    work();
    start.elapsed().as_nanos() as f64 / LISTS as f64
}

fn main() {
    println!("  items  held  shrink_to_fit  copied |  fill, ns  copy, ns  next push, room  next push, no room");
    for len in [3, 5, 10, 20, 100, 1000] {
        let grown = filled(len);
        let mut shrunk = filled(len);
        shrunk.shrink_to_fit();
        let sizes = (held(&grown), held(&shrunk), held(&exact(&grown)));
        let mut times = [vec![], vec![], vec![], vec![]];
        for _ in 0..41 {
            let mut lists = Vec::with_capacity(LISTS);
            times[0].push(timed(|| lists.extend((0..LISTS).map(|_| filled(len)))));
            let mut same = lists.clone();
            times[1].push(timed(|| same.iter_mut().for_each(|items| *items = exact(items))));
            times[2].push(timed(|| lists.iter_mut().for_each(|items| items.push(black_box(1.0)))));
            times[3].push(timed(|| same.iter_mut().for_each(|items| items.push(black_box(1.0)))));
            black_box((&lists, &same));
        }
        let [fill, copy, room, none] = times.map(|mut row| {
            row.sort_by(f64::total_cmp);
            row[row.len() / 2]
        });
        println!("{len:7} {:5} {:14} {:7} | {fill:9.1} {copy:9.1} {room:16.1} {none:19.1}", sizes.0, sizes.1, sizes.2);
    }
}
