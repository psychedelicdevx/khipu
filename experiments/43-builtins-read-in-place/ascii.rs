use std::hint::black_box;
use std::time::Instant;

fn walk(text: &str, at: usize) -> Option<char> {
    text.chars().nth(at)
}

fn whole(text: &str, at: usize) -> Option<char> {
    if text.is_ascii() {
        return text.as_bytes().get(at).map(|byte| char::from(*byte));
    }
    text.chars().nth(at)
}

fn before(text: &str, at: usize) -> Option<char> {
    match text.as_bytes().get(..=at) {
        Some(start) if start.is_ascii() => Some(char::from(start[at])),
        _ => text.chars().nth(at),
    }
}

fn time(find: fn(&str, usize) -> Option<char>, text: &str, at: usize) -> f64 {
    let mut runs: Vec<f64> = (0..15)
        .map(|_| {
            let start = Instant::now();
            (0..2000).for_each(|_| {
                let _ = black_box(find(black_box(text), black_box(at)));
            });
            start.elapsed().as_nanos() as f64 / 2000.0
        })
        .collect();
    runs.sort_by(f64::total_cmp);
    runs[7]
}

fn main() {
    let plain = "the quick brown fox ".repeat(3277);
    let wide = "thé quick brown fox ".repeat(3277);
    println!(
        "{:>10} {:>7} {:>10} {:>14} {:>14}",
        "text", "index", "walk", "test all", "test up to it"
    );
    for (name, text) in [("ASCII", &plain), ("not ASCII", &wide)] {
        for at in [1, 15, 100, 1000, 10000, 60000] {
            let [a, b, c] = [walk, whole, before].map(|find| time(find, text, at));
            println!("{name:>10} {at:>7} {a:>10.1} {b:>14.1} {c:>14.1}");
        }
    }
}
