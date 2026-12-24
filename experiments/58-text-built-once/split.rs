use std::hint::black_box;
use std::rc::Rc;
use std::time::Instant;

fn by_byte<'a>(whole: &'a str, byte: u8) -> impl Iterator<Item = &'a str> {
    let mut rest = Some(whole);
    std::iter::from_fn(move || {
        let text = rest?;
        match text.as_bytes().iter().position(|b| *b == byte) {
            Some(at) => { rest = Some(&text[at + 1..]); Some(&text[..at]) }
            None => { rest = None; Some(text) }
        }
    })
}

fn time(name: &str, texts: &[String], mut f: impl FnMut(&str) -> usize) {
    let mut runs = vec![];
    for _ in 0..15 {
        let t = Instant::now();
        let mut n = 0;
        for _ in 0..200 { for text in texts { n += f(black_box(text)); } }
        runs.push(t.elapsed().as_nanos() as f64 / n as f64);
    }
    runs.sort_by(f64::total_cmp);
    println!("{name:34} {:6.1} ns a part ({:.1} to {:.1})", runs[7], runs[0], runs[14]);
}

fn main() {
    let cities = ["Prishtina", "Lima", "Cusco", "Oslo", "Kyoto"];
    let rows: Vec<String> = (0..1000).map(|i| format!("{i}, {} ,{}.5,{}", cities[i % 5], i % 97, i % 13)).collect();
    let titles: Vec<String> = (0..1000).map(|i| ["the quick brown fox", "über die brücke", "data types and lists", "a long title that goes on for a while as they do"][i % 4].to_string()).collect();
    for (what, texts, sep) in [("cells", &rows, ","), ("words", &titles, " ")] {
        let c = sep.chars().next().unwrap();
        let b = sep.as_bytes()[0];
        let sep = black_box(sep);
        time(&format!("{what} search str"), texts, |t| t.split(sep).map(black_box).count());
        time(&format!("{what} search char"), texts, |t| t.split(c).map(black_box).count());
        time(&format!("{what} search byte"), texts, |t| by_byte(t, b).map(black_box).count());
        time(&format!("{what} make str"), texts, |t| t.split(sep).map(|p| Rc::new(String::from(p))).collect::<Vec<_>>().len());
        time(&format!("{what} make byte"), texts, |t| by_byte(t, b).map(|p| Rc::new(String::from(p))).collect::<Vec<_>>().len());
        time(&format!("{what} replace str"), texts, |t| { black_box(t.replace(sep, "-+")); 1 });
        time(&format!("{what} replace char"), texts, |t| { black_box(t.replace(c, "-+")); 1 });
        time(&format!("{what} replace none"), texts, |t| { black_box(t.replace(black_box("&"), "-+")); 1 });
        time(&format!("{what} replace none char"), texts, |t| { black_box(t.replace(black_box('&'), "-+")); 1 });
    }
}
