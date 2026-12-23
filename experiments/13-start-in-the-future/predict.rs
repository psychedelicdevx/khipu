use std::collections::{BTreeMap, BTreeSet, HashMap};

const FAR: [usize; 7] = [1, 10, 100, 1_000, 10_000, 100_000, 1_000_000];
const NAMES: [&str; 4] = ["last", "stride", "linear", "second differences"];

#[derive(Default)]
struct Loop { line: usize, function: String, vars: Vec<String>, entries: Vec<Vec<f64>>, stale: usize, pushes: bool }

struct Active { id: usize, rows: Vec<f64>, writes: HashMap<(u64, u64), usize>, stale: BTreeSet<usize> }

fn guess(rows: &[f64], width: usize, var: usize, s: usize, d: usize, how: usize) -> f64 {
    let x = |row: usize| rows[row * width + var];
    let far = d as f64;
    let step = x(s) - x(s - 1);
    match how {
        0 => x(s),
        1 => x(s) + far * step,
        2 => x(0) + (s + d) as f64 * (x(1) - x(0)),
        _ => x(s) + far * step + far * (far + 1.0) / 2.0 * (step - (x(s - 1) - x(s - 2))),
    }
}

fn right(looped: &Loop, chosen: &[(usize, usize)], d: usize) -> Option<f64> {
    let width = looped.vars.len();
    let (mut good, mut all) = (0u64, 0u64);
    for rows in &looped.entries {
        for s in 2..(rows.len() / width).saturating_sub(d) {
            all += 1;
            good += u64::from(chosen.iter().all(|&(var, how)| guess(rows, width, var, s, d, how) == rows[(s + d) * width + var]));
        }
    }
    (all > 0).then(|| good as f64 / all as f64)
}

fn worst(looped: &Loop, chosen: &[(usize, usize)]) -> f64 {
    let reached: Vec<f64> = FAR[..4].iter().filter_map(|d| right(looped, chosen, *d)).collect();
    if reached.is_empty() { 0.0 } else { reached.into_iter().fold(1.0, f64::min) }
}

fn choose(looped: &Loop, kinds: usize, free: &[&str]) -> Vec<(usize, usize)> {
    let width = looped.vars.len();
    let moves = |var: usize| looped.entries.iter().any(|rows| rows.chunks(width).any(|row| row[var] != rows[var]));
    (0..width).filter(|var| moves(*var) && !free.contains(&looped.vars[*var].as_str())).map(|var| {
        let best = (0..kinds).max_by(|a, b| worst(looped, &[(var, *a)]).total_cmp(&worst(looped, &[(var, *b)]))).unwrap();
        (var, best)
    }).collect()
}

fn read(path: &str) -> BTreeMap<usize, Loop> {
    let mut loops: BTreeMap<usize, Loop> = std::fs::read_to_string(format!("{path}.names")).unwrap().lines().map(|line| {
        let part: Vec<&str> = line.split('\t').collect();
        (part[0].parse().unwrap(), Loop { function: part[1].into(), line: part[2].parse().unwrap(),
            vars: part[3].split(',').map(String::from).collect(), ..Loop::default() })
    }).collect();
    let bytes = std::fs::read(path).unwrap();
    let mut words = bytes.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().unwrap()));
    let mut active: Vec<Active> = Vec::new();
    while let Some(tag) = words.next() {
        let mut word = || words.next().unwrap();
        match tag as u64 {
            1 => active.push(Active { id: word() as usize, rows: Vec::new(), writes: HashMap::new(), stale: BTreeSet::new() }),
            2 => {
                let mut done = active.pop().unwrap();
                let looped = loops.get_mut(&done.id).unwrap();
                assert!(done.id == word() as usize);
                done.rows.truncate(done.rows.len().saturating_sub(looped.vars.len()));
                looped.stale += done.stale.len();
                looped.entries.push(done.rows);
            }
            3 => {
                let (id, width) = (word() as usize, word() as usize);
                let top = active.last_mut().unwrap();
                assert!(top.id == id && width == loops[&id].vars.len());
                top.rows.extend((0..width).map(|_| word()));
            }
            kind => {
                let place = (word().to_bits(), word().to_bits());
                for one in &mut active {
                    let looped = loops.get_mut(&one.id).unwrap();
                    let turn = one.rows.len() / looped.vars.len();
                    if kind == 4 {
                        if one.writes.get(&place).is_some_and(|wrote| *wrote < turn) { one.stale.insert(turn); }
                    } else {
                        one.writes.insert(place, turn);
                        looped.pushes |= kind == 6;
                    }
                }
            }
        }
    }
    assert!(active.is_empty());
    loops
}

fn block_end(source: &[&str], start: usize) -> usize {
    let mut depth = 0i32;
    for (at, text) in source.iter().enumerate().skip(start - 1) {
        depth += text.replace("${", "(").matches('{').count() as i32 - text.matches('}').count() as i32 + text.matches("${").count() as i32;
        if depth <= 0 { return at + 1 }
    }
    source.len()
}

fn around(line: usize, source: &[&str], loops: &BTreeMap<usize, Loop>, alias: &str, seen: &mut BTreeSet<usize>) -> BTreeSet<usize> {
    let mut found: BTreeSet<usize> = loops.iter().filter(|(_, l)| (l.line..=block_end(source, l.line)).contains(&line)).map(|(id, _)| *id).collect();
    for (at, text) in source.iter().enumerate() {
        let Some(name) = text.strip_prefix("fn ").and_then(|t| t.split('(').next()) else { continue };
        if !(at + 1..=block_end(source, at + 1)).contains(&line) || !seen.insert(at) { continue }
        let caller = alias.split_once('=').filter(|(_, target)| *target == name).map_or(name, |(caller, _)| caller);
        let calls = format!("{caller}(");
        for (from, text) in source.iter().enumerate() {
            if !(at..block_end(source, at + 1)).contains(&from) && text.replace("spawn(", "").contains(&calls) {
                found.extend(around(from + 1, source, loops, alias, seen));
            }
        }
    }
    found
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, trace, times, program, free, alias] = &args[..] else { panic!("predict <trace> <times> <program> <reductions> <alias>") };
    let loops = read(trace);
    let source = std::fs::read_to_string(program).unwrap();
    let source: Vec<&str> = source.lines().collect();
    let samples: Vec<(usize, f64)> = std::fs::read_to_string(times).unwrap().lines().map(|l| {
        let (line, count) = l.split_once('\t').unwrap();
        (line.parse().unwrap(), count.parse().unwrap())
    }).collect();
    let nests: Vec<(BTreeSet<usize>, f64)> = samples.iter().map(|(line, n)| (around(*line, &source, &loops, alias, &mut BTreeSet::new()), *n)).collect();
    let free: Vec<&str> = free.split(',').collect();
    let mut verdicts: [BTreeSet<usize>; 4] = Default::default();
    for (id, l) in &loops {
        let width = l.vars.len();
        let turns: Vec<usize> = l.entries.iter().map(|rows| rows.len() / width).collect();
        let inside: f64 = nests.iter().filter(|(nest, _)| nest.contains(id)).map(|(_, n)| n).sum();
        println!("line {} {} entries {} iterations {} longest {} samples {inside}", l.line, l.function, turns.len(), turns.iter().sum::<usize>(), turns.iter().max().unwrap_or(&0));
        println!("    iterations reading an earlier iteration's write {}{}", l.stale, if l.pushes { ", pushes" } else { "" });
        for (at, (kinds, free)) in [(3, &[][..]), (4, &[][..]), (3, &free[..])].into_iter().enumerate() {
            let chosen = choose(l, kinds, free);
            let far: Vec<String> = FAR.iter().map(|d| right(l, &chosen, *d).map_or("-".into(), |r| format!("{:.2}", 100.0 * r))).collect();
            let yes = l.stale == 0 && worst(l, &chosen) >= 0.99;
            if yes { verdicts[at].insert(*id); }
            if yes && at == 0 && !l.pushes { verdicts[3].insert(*id); }
            let each: Vec<String> = chosen.iter().map(|&(var, how)| format!("{} {} {:.2}", l.vars[var], NAMES[how], 100.0 * worst(l, &[(var, how)]))).collect();
            println!("    {} {} right at {} | {}", ["line", "second", "reductions"][at], if yes { "YES" } else { "no" }, far.join(" "), each.join(", "));
        }
    }
    let total: f64 = nests.iter().map(|(_, n)| n).sum();
    let looped: f64 = nests.iter().filter(|(nest, _)| !nest.is_empty()).map(|(_, n)| n).sum();
    let share = |good: &BTreeSet<usize>| nests.iter().filter(|(nest, _)| nest.intersection(good).next().is_some()).map(|(_, n)| n).sum::<f64>() / total;
    println!("SHARES {:.4} {:.4} {:.4} {:.4} {:.4}", looped / total, share(&verdicts[0]), share(&verdicts[3]), share(&verdicts[1]), share(&verdicts[2]));
}
