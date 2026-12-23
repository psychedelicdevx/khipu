use std::collections::{BTreeMap, HashMap};

struct Step {
    kind: u8,
    symbol: usize,
    depth: usize,
    place: Option<String>,
    inputs: Vec<(Option<usize>, u64)>,
}

struct Run {
    route: String,
    steps: Vec<Step>,
    answer: String,
    first: usize,
}

#[derive(Default, Clone)]
struct Sum {
    requests: usize,
    all: usize,
    aligned: usize,
    equal: usize,
    strict: usize,
    anywhere: usize,
    bare: usize,
    bare_equal: usize,
    natives: usize,
    natives_equal: usize,
    outside: usize,
    whole: usize,
    answers: usize,
    calls: usize,
    entering: usize,
    entering_changed: usize,
    inputs: usize,
    lowest: f64,
    highest: f64,
}

fn route(label: &str) -> String {
    let path = label.split('?').next().unwrap();
    path.split('/')
        .map(|piece| {
            if !piece.is_empty() && piece.bytes().all(|b| b.is_ascii_digit()) {
                ":n"
            } else {
                piece
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn read(text: &str) -> (Vec<Run>, Vec<String>) {
    let (mut runs, mut names) = (Vec::<Run>::new(), Vec::new());
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next().unwrap() {
            "R" => {
                let mut rest = line[2..].splitn(2, ' ');
                let first = rest.next().unwrap().parse().unwrap();
                runs.push(Run {
                    route: route(rest.next().unwrap()),
                    steps: Vec::new(),
                    answer: String::new(),
                    first,
                });
            }
            "E" => runs.last_mut().unwrap().answer = words.next().unwrap().into(),
            "S" => names.push(line.splitn(3, ' ').nth(2).unwrap().to_string()),
            kind => {
                let symbol = words.next().unwrap().parse().unwrap();
                let depth = words.next().unwrap().parse().unwrap();
                let place = words.next().filter(|p| *p != "-").map(String::from);
                let inputs = words
                    .map(|word| {
                        let (object, value) = word.split_once(':').unwrap();
                        (
                            object[1..].parse().ok(),
                            u64::from_str_radix(value, 16).unwrap(),
                        )
                    })
                    .collect();
                runs.last_mut().unwrap().steps.push(Step {
                    kind: kind.as_bytes()[0],
                    symbol,
                    depth,
                    place,
                    inputs,
                });
            }
        }
    }
    (runs, names)
}

fn align(a: &[usize], b: &[usize]) -> Vec<(usize, usize)> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a_rest, b_rest) = (&a[head..], &b[head..]);
    let tail = a_rest
        .iter()
        .rev()
        .zip(b_rest.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (x, y) = (
        &a_rest[..a_rest.len() - tail],
        &b_rest[..b_rest.len() - tail],
    );
    let wide = y.len() + 1;
    let mut longest = vec![0u32; (x.len() + 1) * wide];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            longest[i * wide + j] = if x[i] == y[j] {
                longest[(i + 1) * wide + j + 1] + 1
            } else {
                longest[(i + 1) * wide + j].max(longest[i * wide + j + 1])
            };
        }
    }
    let mut pairs: Vec<_> = (0..head).map(|i| (i, i)).collect();
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i] == y[j] {
            pairs.push((head + i, head + j));
            i += 1;
            j += 1;
        } else if longest[(i + 1) * wide + j] >= longest[i * wide + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs.extend((0..tail).map(|k| (a.len() - tail + k, b.len() - tail + k)));
    pairs
}

fn places(run: &Run) -> HashMap<&str, Vec<&str>> {
    let mut places = HashMap::new();
    for step in &run.steps {
        if let Some((place, value)) = step.place.as_deref().and_then(|p| p.split_once('=')) {
            let seen: &mut Vec<&str> = places.entry(place).or_default();
            if !seen.contains(&value) {
                seen.push(value);
            }
        }
    }
    places
}

fn compare(
    old: &Run,
    new: &Run,
    names: &[String],
    sum: &mut Sum,
    by: &mut BTreeMap<usize, (usize, usize)>,
) {
    let symbols = |run: &Run| run.steps.iter().map(|s| s.symbol).collect::<Vec<_>>();
    let pairs = align(&symbols(old), &symbols(new));
    let mut partner: HashMap<usize, usize> = HashMap::new();
    let mut taken: HashMap<usize, usize> = HashMap::new();
    let mut equal = vec![false; new.steps.len()];
    let mut strict = vec![false; new.steps.len()];
    for &(i, j) in &pairs {
        let (a, b) = (&old.steps[i], &new.steps[j]);
        let same = |x: Option<usize>, y: Option<usize>, p: &mut HashMap<_, _>, t: &mut HashMap<_, _>| {
            let (Some(x), Some(y)) = (x, y) else {
                return x.is_none() && y.is_none();
            };
            if x == y || p.get(&x) == Some(&y) {
                return true;
            }
            if x < old.first || y < new.first || p.contains_key(&x) || t.contains_key(&y) {
                return false;
            }
            p.insert(x, y);
            t.insert(y, x);
            true
        };
        let mut all = a.inputs.len() == b.inputs.len();
        for (x, y) in a.inputs.iter().zip(&b.inputs) {
            all &= if x.0.is_some() || y.0.is_some() {
                same(x.0, y.0, &mut partner, &mut taken)
            } else {
                x.1 == y.1
            };
        }
        let outside = b.kind == b'O';
        equal[j] = all && !outside;
        strict[j] = !outside
            && a.inputs.len() == b.inputs.len()
            && a.inputs.iter().zip(&b.inputs).all(|(x, y)| x.1 == y.1);
    }
    let mut done: HashMap<(usize, Vec<u64>), usize> = HashMap::new();
    let whole = |step: &Step| (step.symbol, step.inputs.iter().map(|i| i.1).collect::<Vec<_>>());
    old.steps.iter().for_each(|step| *done.entry(whole(step)).or_default() += 1);
    let anywhere: Vec<bool> = new
        .steps
        .iter()
        .map(|step| {
            let left = done.get_mut(&whole(step)).filter(|left| **left > 0);
            left.map(|left| *left -= 1).is_some() && step.kind != b'O'
        })
        .collect();
    let alone = new
        .steps
        .iter()
        .all(|step| step.kind != b'O' || names[step.symbol].ends_with(" metrics_route#"));
    let count = |test: &dyn Fn(usize) -> bool| (0..new.steps.len()).filter(|j| test(*j)).count();
    let kind = |j: usize| new.steps[j].kind;
    let here = count(&|j| equal[j]);
    let share = here as f64 / new.steps.len() as f64;
    sum.lowest = if sum.requests == 0 { share } else { sum.lowest.min(share) };
    sum.highest = sum.highest.max(share);
    sum.requests += 1;
    sum.all += new.steps.len();
    sum.aligned += pairs.len();
    sum.equal += here;
    sum.strict += count(&|j| strict[j]);
    sum.anywhere += count(&|j| equal[j] || anywhere[j]);
    sum.bare += count(&|j| kind(j) == b'N');
    sum.bare_equal += count(&|j| kind(j) == b'N' && equal[j]);
    sum.natives += count(&|j| kind(j) == b'P');
    sum.natives_equal += count(&|j| kind(j) == b'P' && equal[j]);
    sum.outside += count(&|j| kind(j) == b'O');
    sum.inputs += new.steps.iter().map(|s| s.inputs.len()).sum::<usize>();
    sum.answers += usize::from(old.answer == new.answer);
    for (j, step) in new.steps.iter().enumerate() {
        let entry = by.entry(step.symbol).or_default();
        entry.0 += 1;
        entry.1 += usize::from(equal[j]);
    }
    let (kept, found) = (places(old), places(new));
    let changed = found
        .iter()
        .filter(|(place, value)| kept.get(*place) != Some(value))
        .count();
    sum.entering += found.len();
    sum.entering_changed += changed;
    sum.whole += usize::from(changed == 0 && alone && old.steps.len() == new.steps.len());
    let mut j = 0;
    while j < new.steps.len() {
        let depth = new.steps[j].depth;
        let end = (j + 1..new.steps.len())
            .find(|k| new.steps[*k].depth <= depth)
            .unwrap_or(new.steps.len());
        let calls = end > j + 1;
        if (calls || kind(j) == b'P') && (j..end).all(|k| strict[k]) {
            sum.calls += end - j;
            j = end;
        } else {
            j += 1;
        }
    }
}

fn test() {
    let symbols = |text: &str| text.bytes().map(usize::from).collect::<Vec<_>>();
    assert_eq!(align(&symbols("abcde"), &symbols("abcde")).len(), 5);
    assert_eq!(align(&symbols("abcde"), &symbols("abxde")), [(0, 0), (1, 1), (3, 3), (4, 4)]);
    assert_eq!(align(&symbols("abababc"), &symbols("ababc")).len(), 5);
    assert_eq!(align(&symbols("abcbdab"), &symbols("bdcaba")).len(), 4);
    let trace = "\
S 0 a\nS 1 b\nS 2 c\nS 3 d metrics_route#\n\
R 10 GET /a/1?x=1\nN 0 0 -\nB 1 0 0.1=7 o10:5 v:7\nB 1 0 - o11:1 v:8\nP 2 0 - v:3\nO 3 0 - v:3\nE 1\n\
R 20 GET /a/2?x=1\nN 0 0 -\nB 1 0 0.1=7 o20:6 v:7\nB 1 0 - o20:1 v:8\nP 2 0 - v:3\nO 3 0 - v:3\nE 1\n";
    let (runs, names) = read(trace);
    assert_eq!((names.len(), runs[1].route.as_str()), (4, "GET /a/:n"));
    let mut sum = Sum::default();
    compare(&runs[0], &runs[1], &names, &mut sum, &mut BTreeMap::new());
    assert_eq!((sum.all, sum.aligned, sum.equal, sum.strict), (5, 5, 3, 3));
    assert_eq!(sum.anywhere, 4);
    assert_eq!((sum.outside, sum.natives_equal, sum.whole, sum.answers), (1, 1, 1, 1));
    println!("the comparer agrees with the known answers");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "test" {
        return test();
    }
    let (mut runs, names) = read(&std::fs::read_to_string(&args[0]).expect("trace"));
    runs.drain(..args[1].parse::<usize>().expect("how many requests to leave out"));
    let mut by_route = Sum::default();
    let mut by_order = Sum::default();
    let mut symbols = BTreeMap::new();
    let mut last: HashMap<&str, &Run> = HashMap::new();
    for (at, run) in runs.iter().enumerate() {
        if at > 0 {
            compare(&runs[at - 1], run, &names, &mut by_order, &mut BTreeMap::new());
        }
        if let Some(old) = last.insert(&run.route, run) {
            compare(old, run, &names, &mut by_route, &mut symbols);
        }
    }
    for (what, s) in [("order", &by_order), ("route", &by_route)] {
        let of = |part: usize, whole: usize| 100.0 * part as f64 / whole.max(1) as f64;
        let each = |part: usize| part as f64 / s.requests as f64;
        println!(
            "{what} requests={} instructions={:.1} aligned={:.1}% equal={:.1}% ({:.1}-{:.1}) with-inputs={:.1}% strict={:.1}% anywhere={:.1}% natives={:.1} natives-equal={:.1}% outside={:.1} whole={:.1}% answers={:.1}% calls={:.1}% entering={:.1} entering-changed={:.1} inputs={:.1}",
            s.requests,
            each(s.all),
            of(s.aligned, s.all),
            of(s.equal, s.all),
            100.0 * s.lowest,
            100.0 * s.highest,
            of(s.equal - s.bare_equal, s.all - s.bare),
            of(s.strict, s.all),
            of(s.anywhere, s.all),
            each(s.natives),
            of(s.natives_equal, s.natives),
            each(s.outside),
            of(s.whole, s.requests),
            of(s.answers, s.requests),
            of(s.calls, s.all),
            each(s.entering),
            each(s.entering_changed),
            each(s.inputs),
        );
    }
    if args.len() > 2 {
        for (symbol, (all, equal)) in &symbols {
            println!(
                "{:8.2} {:6.1}% {}",
                *all as f64 / by_route.requests as f64,
                100.0 * *equal as f64 / *all as f64,
                names[*symbol]
            );
        }
    }
}
