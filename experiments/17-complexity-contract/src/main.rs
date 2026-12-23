use std::time::Instant;

use khipu::cost::{Point, outgrown};
use khipu::interpreter::Interpreter;
use khipu::parser::{Block, Parser};

const CLASSES: [(&str, fn(f64) -> f64); 6] = [
    ("one", |_| 1.0),
    ("logn", f64::log2),
    ("n", |n| n),
    ("nlogn", |n| n * n.log2()),
    ("nn", |n| n * n),
    ("nnlogn", |n| n * n * n.log2()),
];
const REPEATS: usize = 7;
const SHORTEST: f64 = 100e-6;
const MOST_WORK: f64 = 500_000.0;

struct Case {
    kind: String,
    class: usize,
    name: String,
    source: String,
}

fn cases() -> Vec<Case> {
    let mut found: Vec<Case> = Vec::new();
    for line in include_str!("../functions.txt").lines() {
        if line.starts_with(' ') {
            let case = found.last_mut().unwrap();
            case.source.push_str(line);
            case.source.push('\n');
            continue;
        }
        let (head, body) = line.split_once(": ").unwrap_or((line, ""));
        let words: Vec<&str> = head.split(' ').collect();
        let mut source = format!("fn {}(xs: list<number>) -> any {{\n", words[2]);
        if !body.is_empty() {
            source.push_str(&format!("    return {body}\n"));
        }
        found.push(Case {
            kind: words[0].to_string(),
            class: CLASSES
                .iter()
                .position(|(name, _)| *name == words[1])
                .unwrap(),
            name: words[2].to_string(),
            source,
        });
    }
    found
        .iter_mut()
        .for_each(|case| case.source.push_str("}\n"));
    found
}

fn parse(source: &str) -> Block {
    Parser::parse(source).unwrap_or_else(|error| panic!("{}\n{source}", error.message))
}

fn ready(case: &Case, sizes: &[usize], seed: usize) -> Interpreter {
    let mut interpreter = Interpreter::new();
    let mut source = case.source.clone();
    let step = 7919 + 2 * seed;
    for n in sizes {
        source.push_str(&format!(
            "let mixed_{n} = range(0, {n}).map(fn(i: number) -> number {{ return (i * {step} * 37 + {seed}) % 1000003 }})\n\
             let sorted_{n} = mixed_{n}.sorted()\nlet same_{n} = mixed_{n}.map(fn(x: number) -> number {{ return 7 }})\n"
        ));
    }
    for n in sizes {
        source.push_str(&format!("let shuffled_{n} = {:?}\n", shuffled(*n, seed)));
    }
    interpreter
        .run(&parse(&source))
        .unwrap_or_else(|e| panic!("{} {}", case.name, e.message));
    interpreter
}

fn shuffled(n: usize, seed: usize) -> Vec<usize> {
    let mut state = seed as u64 + 1;
    let mut items: Vec<usize> = (0..n).map(|i| i * (1_000_000 / n) + 1).collect();
    for at in (1..n).rev() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        items.swap(at, (state >> 33) as usize % (at + 1));
    }
    items
}

fn call(case: &Case, shape: &str, n: usize) -> Block {
    parse(&format!("{}({shape}_{n})", case.name))
}

fn count(case: &Case, shape: &str, sizes: &[usize], seed: usize) -> Vec<(f64, f64)> {
    let mut interpreter = ready(case, sizes, seed);
    let mut points = Vec::new();
    for &n in sizes {
        let Ok(work) = interpreter.work_of(&call(case, shape, n), 200) else {
            break;
        };
        points.push((n as f64, work as f64));
        if work as f64 > MOST_WORK {
            break;
        }
    }
    points
}

fn time(case: &Case, shape: &str, sizes: &[usize], seed: usize) -> Vec<(f64, f64)> {
    let mut interpreter = ready(case, sizes, seed);
    let mut best: Vec<(f64, f64, usize)> = Vec::new();
    for &n in sizes {
        let call = call(case, shape, n);
        let mut once = f64::MAX;
        for _ in 0..3 {
            let start = Instant::now();
            interpreter.run(&call).unwrap();
            once = once.min(start.elapsed().as_secs_f64());
        }
        best.push((n as f64, f64::MAX, (SHORTEST / once).ceil() as usize));
        if once > 0.02 {
            break;
        }
    }
    for _ in 0..REPEATS {
        for (n, best, batch) in &mut best {
            let call = call(case, shape, *n as usize);
            let start = Instant::now();
            for _ in 0..*batch {
                interpreter.run(&call).unwrap();
            }
            *best = best.min(start.elapsed().as_secs_f64() / *batch as f64);
        }
    }
    best.into_iter().map(|(n, best, _)| (n, best)).collect()
}

fn outgrows(points: &[(f64, f64)]) -> Option<bool> {
    let last = points.get(points.len().checked_sub(4)?..)?;
    let each: Vec<f64> = last
        .iter()
        .map(|(promised, work)| work / promised)
        .collect();
    let average = (each[3] - each[0]) / 3.0;
    Some(each[3] > each[0] * 1.1 && each[3] - each[2] >= 0.6 * average)
}

fn kept_rule(points: &[(f64, f64)]) -> usize {
    CLASSES
        .iter()
        .position(|(_, class)| {
            let points: Vec<_> = points
                .iter()
                .map(|&(size, work)| Point {
                    size,
                    promised: class(size),
                    work,
                })
                .collect();
            outgrown(&points) == Some(None)
        })
        .unwrap_or(CLASSES.len())
}

fn share_rule(points: &[(f64, f64)]) -> usize {
    CLASSES
        .iter()
        .position(|(_, class)| {
            let shares: Vec<_> = points.iter().map(|&(n, work)| (class(n), work)).collect();
            outgrows(&shares) == Some(false)
        })
        .unwrap_or(CLASSES.len())
}

fn fit_rule(points: &[(f64, f64)]) -> usize {
    let error = |class: fn(f64) -> f64| {
        let (mut s, mut x, mut y, mut xx, mut xy) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for &(n, work) in points {
            let (g, w) = (class(n), 1.0 / (work * work));
            s += w;
            x += w * g;
            y += w * work;
            xx += w * g * g;
            xy += w * g * work;
        }
        let spread = s * xx - x * x;
        let slope = if spread > s * xx * 1e-12 {
            ((s * xy - x * y) / spread).max(0.0)
        } else {
            0.0
        };
        let base = (y - slope * x) / s;
        points
            .iter()
            .map(|&(n, work)| ((base + slope * class(n)) / work - 1.0).powi(2))
            .sum::<f64>()
    };
    let errors: Vec<f64> = CLASSES.iter().map(|(_, class)| error(*class)).collect();
    (0..errors.len())
        .min_by(|&a, &b| errors[a].total_cmp(&errors[b]))
        .unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, way, kinds, runs, largest] = &args[..] else {
        panic!(
            "usage: complexity count|time library|right|wrong|later|fresh|all runs largest-size"
        );
    };
    let (runs, largest): (usize, usize) = (runs.parse().unwrap(), largest.parse().unwrap());
    let sizes: Vec<usize> = (4..)
        .map(|power| 1 << power)
        .take_while(|n| *n <= largest)
        .collect();
    let show = std::env::var("POINTS").is_ok();
    let first: usize = std::env::var("FIRST").map_or(0, |first| first.parse().unwrap());
    println!(
        "function                            class    rule   flagged as worse than its class   named exactly   by class"
    );
    for case in cases()
        .iter()
        .filter(|case| kinds == "all" || case.kind == *kinds)
    {
        let mut named = [[0; CLASSES.len() + 1]; 3];
        for run in first..first + runs {
            let mut worst = [0; 3];
            let mixed = if std::env::var("SHUFFLED").is_ok() {
                "shuffled"
            } else {
                "mixed"
            };
            for shape in [mixed, "sorted", "same"] {
                let points = match way.as_str() {
                    "count" => count(case, shape, &sizes, run),
                    _ => time(case, shape, &sizes, run),
                };
                if show {
                    println!("  {} {shape} {points:?}", case.name);
                }
                worst[0] = worst[0].max(share_rule(&points));
                worst[1] = worst[1].max(fit_rule(&points));
                worst[2] = worst[2].max(kept_rule(&points));
            }
            for (named, worst) in named.iter_mut().zip(worst) {
                named[worst] += 1;
            }
        }
        for (rule, named) in ["share", "fit", "kept"].iter().zip(named) {
            let flagged: usize = named[case.class + 1..].iter().sum();
            let by: Vec<String> = CLASSES
                .iter()
                .map(|(name, _)| *name)
                .chain(["worse"])
                .zip(named)
                .filter(|(_, times)| *times > 0)
                .map(|(name, times)| format!("{name} {times}"))
                .collect();
            println!(
                "{:7} {:36} {:6} {rule:6} {flagged:4}/{runs}   {:4}/{runs}   {}",
                case.kind,
                case.name,
                CLASSES[case.class].0,
                named[case.class],
                by.join(", ")
            );
        }
    }
}
