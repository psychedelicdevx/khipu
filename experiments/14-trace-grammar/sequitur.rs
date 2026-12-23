use std::collections::{HashMap, HashSet};

const RULE: u32 = 1 << 31;
const GUARD: u32 = 1 << 30;
const NONE: u32 = u32::MAX;

#[derive(Default)]
struct Sequitur {
    next: Vec<u32>,
    prev: Vec<u32>,
    value: Vec<u32>,
    free: Vec<u32>,
    guard: Vec<u32>,
    uses: Vec<u32>,
    digrams: HashMap<(u32, u32), u32>,
}

impl Sequitur {
    fn symbol(&mut self, value: u32) -> u32 {
        if value & RULE != 0 {
            self.uses[(value & !RULE) as usize] += 1;
        }
        if let Some(at) = self.free.pop() {
            (self.next[at as usize], self.prev[at as usize], self.value[at as usize]) = (NONE, NONE, value);
            return at;
        }
        self.next.push(NONE);
        self.prev.push(NONE);
        self.value.push(value);
        self.value.len() as u32 - 1
    }
    fn rule(&mut self) -> u32 {
        let rule = self.guard.len() as u32;
        let guard = self.symbol(GUARD | rule);
        (self.next[guard as usize], self.prev[guard as usize]) = (guard, guard);
        self.guard.push(guard);
        self.uses.push(0);
        rule
    }
    fn n(&self, s: u32) -> u32 { self.next[s as usize] }
    fn p(&self, s: u32) -> u32 { self.prev[s as usize] }
    fn v(&self, s: u32) -> u32 { self.value[s as usize] }
    fn is_guard(&self, s: u32) -> bool { self.v(s) & RULE == 0 && self.v(s) & GUARD != 0 }
    fn pair(&self, s: u32) -> Option<(u32, u32)> {
        let next = self.n(s);
        (next != NONE && !self.is_guard(s) && !self.is_guard(next)).then(|| (self.v(s), self.v(next)))
    }
    fn forget(&mut self, s: u32) {
        if let Some(pair) = self.pair(s) && self.digrams.get(&pair) == Some(&s) {
            self.digrams.remove(&pair);
        }
    }
    fn middle_of_three(&self, s: u32) -> bool {
        let (p, n) = (self.p(s), self.n(s));
        p != NONE && n != NONE && self.v(p) == self.v(s) && self.v(n) == self.v(s)
    }
    fn join(&mut self, left: u32, right: u32) {
        if self.n(left) != NONE {
            self.forget(left);
            if self.middle_of_three(right) {
                let pair = self.pair(right).unwrap();
                self.digrams.insert(pair, right);
            }
            if self.middle_of_three(left) {
                let before = self.p(left);
                let pair = self.pair(before).unwrap();
                self.digrams.insert(pair, before);
            }
        }
        self.next[left as usize] = right;
        self.prev[right as usize] = left;
    }
    fn insert_after(&mut self, at: u32, new: u32) {
        let after = self.n(at);
        self.join(new, after);
        self.join(at, new);
    }
    fn delete(&mut self, s: u32) {
        let (p, n) = (self.p(s), self.n(s));
        self.join(p, n);
        self.forget(s);
        if self.v(s) & RULE != 0 {
            let rule = (self.v(s) & !RULE) as usize;
            self.uses[rule] -= 1;
        }
        self.free.push(s);
    }
    fn check(&mut self, s: u32) -> bool {
        let Some(pair) = self.pair(s) else { return false };
        match self.digrams.get(&pair).copied() {
            None => { self.digrams.insert(pair, s); false }
            Some(found) if self.n(found) == s || found == s || self.n(s) == found => found != s,
            Some(found) => { self.matched(s, found); true }
        }
    }
    fn substitute(&mut self, s: u32, rule: u32) {
        let before = self.p(s);
        self.delete(self.n(before));
        self.delete(self.n(before));
        let new = self.symbol(RULE | rule);
        self.insert_after(before, new);
        if !self.check(before) {
            self.check(self.n(before));
        }
    }
    fn matched(&mut self, s: u32, found: u32) {
        let after = self.n(self.n(found));
        let rule = if self.is_guard(self.p(found)) && self.is_guard(after) {
            let rule = self.v(after) & !GUARD;
            self.substitute(s, rule);
            rule
        } else {
            let rule = self.rule();
            for value in [self.v(s), self.v(self.n(s))] {
                let copy = self.symbol(value);
                self.insert_after(self.p(self.guard[rule as usize]), copy);
            }
            self.substitute(found, rule);
            self.substitute(s, rule);
            let first = self.n(self.guard[rule as usize]);
            let pair = self.pair(first).unwrap();
            self.digrams.insert(pair, first);
            rule
        };
        for end in [self.n(self.guard[rule as usize]), self.p(self.guard[rule as usize])] {
            if self.v(end) & RULE != 0 && self.uses[(self.v(end) & !RULE) as usize] == 1 {
                self.expand(end);
            }
        }
    }
    fn expand(&mut self, s: u32) {
        let rule = (self.v(s) & !RULE) as usize;
        let (left, right, guard) = (self.p(s), self.n(s), self.guard[rule]);
        let (first, last) = (self.n(guard), self.p(guard));
        self.forget(left);
        self.forget(s);
        self.next[left as usize] = NONE;
        self.next[last as usize] = NONE;
        self.join(left, first);
        self.join(last, right);
        for at in [left, last] {
            if let Some(pair) = self.pair(at) {
                self.digrams.entry(pair).or_insert(at);
            }
        }
        self.uses[rule] = 0;
        self.guard[rule] = NONE;
        self.free.extend([s, guard]);
    }
    fn grammar(trace: &[u32]) -> Vec<Vec<u32>> {
        let mut s = Sequitur::default();
        s.rule();
        for &value in trace {
            let new = s.symbol(value);
            let guard = s.guard[0];
            let last = s.p(guard);
            s.insert_after(last, new);
            s.check(last);
        }
        let live: Vec<usize> = (0..s.guard.len()).filter(|r| s.guard[*r] != NONE).collect();
        let place: HashMap<usize, u32> = live.iter().enumerate().map(|(at, r)| (*r, at as u32)).collect();
        live.iter().map(|rule| {
            let mut body = Vec::new();
            let mut at = s.n(s.guard[*rule]);
            while at != s.guard[*rule] {
                let v = s.v(at);
                body.push(if v & RULE != 0 { RULE | place[&((v & !RULE) as usize)] } else { v });
                at = s.n(at);
            }
            body
        }).collect()
    }
}

fn rules(body: &[u32]) -> impl Iterator<Item = usize> + '_ {
    body.iter().filter(|v| **v & RULE != 0).map(|v| (v & !RULE) as usize)
}

fn bottom_up(grammar: &[Vec<u32>]) -> Vec<usize> {
    let (mut order, mut seen, mut stack) = (Vec::new(), vec![false; grammar.len()], vec![(0, false)]);
    while let Some((rule, done)) = stack.pop() {
        if done {
            order.push(rule);
        } else if !std::mem::replace(&mut seen[rule], true) {
            stack.push((rule, true));
            stack.extend(rules(&grammar[rule]).filter(|r| !seen[*r]).map(|r| (r, false)));
        }
    }
    order
}

fn expansion(grammar: &[Vec<u32>], rule: usize) -> Vec<u32> {
    let (mut out, mut stack) = (Vec::new(), vec![RULE | rule as u32]);
    while let Some(v) = stack.pop() {
        if v & RULE != 0 { stack.extend(grammar[(v & !RULE) as usize].iter().rev()) } else { out.push(v) }
    }
    out
}

struct Top { rule: usize, length: u64, times: u64, gain: u64 }

fn top(grammar: &[Vec<u32>], count: usize, limit: u64) -> Vec<Top> {
    let order = bottom_up(grammar);
    let mut length = vec![0u64; grammar.len()];
    for &r in &order {
        length[r] = grammar[r].iter().map(|v| if v & RULE != 0 { length[(v & !RULE) as usize] } else { 1 }).sum();
    }
    let mut chosen: Vec<Top> = Vec::new();
    let mut taken = HashSet::new();
    for _ in 0..count {
        let mut covered = vec![0u64; grammar.len()];
        for &r in &order {
            covered[r] = if taken.contains(&r) { length[r] } else { rules(&grammar[r]).map(|c| covered[c]).sum() };
        }
        let mut times = vec![0u64; grammar.len()];
        times[0] = 1;
        for &r in order.iter().rev().filter(|r| !taken.contains(*r)) {
            for c in rules(&grammar[r]) { times[c] += times[r] }
        }
        let gain = |r: usize| times[r] * (length[r] - covered[r]);
        let Some(best) = (1..grammar.len()).filter(|r| length[*r] <= limit).max_by_key(|r| (gain(*r), length[*r])) else { break };
        if gain(best) == 0 { break }
        chosen.push(Top { rule: best, length: length[best], times: times[best], gain: gain(best) });
        taken.insert(best);
    }
    chosen
}

const BASE: u64 = 1_000_003;
const PRIME: u128 = (1 << 61) - 1;
fn mix(hash: u64, by: u64, add: u64) -> u64 { ((u128::from(hash) * u128::from(by) + u128::from(add)) % PRIME) as u64 }
fn hash(values: &[u32]) -> u64 { values.iter().fold(0, |h, v| mix(h, BASE, u64::from(*v) + 1)) }

fn replay(pieces: &[Vec<u32>], trace: &[u32]) -> (f64, f64) {
    let mut starts: HashMap<u32, Vec<usize>> = HashMap::new();
    for (at, piece) in pieces.iter().enumerate() { starts.entry(piece[0]).or_default().push(at) }
    let (mut prefix, mut power) = (vec![0u64], vec![1u64]);
    for v in trace {
        prefix.push(mix(*prefix.last().unwrap(), BASE, u64::from(*v) + 1));
        power.push(mix(*power.last().unwrap(), BASE, 0));
    }
    let hashes: Vec<u64> = pieces.iter().map(|piece| hash(piece)).collect();
    let fits = |piece: usize, at: usize| {
        let end = at + pieces[piece].len();
        end < prefix.len() && mix(prefix[at], power[end - at], hashes[piece]) == prefix[end]
    };
    let (mut at, mut covered, mut entries, mut bails) = (0, 0, 0u64, 0u64);
    while at < trace.len() {
        let mut step = 1;
        if let Some(here) = starts.get_mut(&trace[at]) {
            for turn in 0..here.len() {
                entries += 1;
                if fits(here[turn], at) {
                    let hit = here.remove(turn);
                    here.insert(0, hit);
                    step = pieces[hit].len();
                    covered += step;
                    break;
                }
                bails += 1;
            }
        }
        at += step;
    }
    (100.0 * covered as f64 / trace.len() as f64, 100.0 * bails as f64 / entries.max(1) as f64)
}

fn period(text: &[u32]) -> usize {
    let mut fail = vec![0usize; text.len()];
    for at in 1..text.len() {
        let mut k = fail[at - 1];
        while k > 0 && text[k] != text[at] { k = fail[k - 1] }
        fail[at] = k + usize::from(text[k] == text[at]);
    }
    text.len() - fail[text.len() - 1]
}

fn read(path: &str, ids: &mut HashMap<String, u32>, names: &mut Vec<String>) -> Vec<u32> {
    let text = std::fs::read_to_string(format!("{path}.names")).unwrap();
    let map: Vec<u32> = text.lines().map(|line| *ids.entry(line.to_string()).or_insert_with(|| {
        names.push(line.to_string());
        names.len() as u32 - 1
    })).collect();
    std::fs::read(path).unwrap().chunks_exact(4).map(|b| map[u32::from_le_bytes(b.try_into().unwrap()) as usize])
        .filter(|id| !names[*id as usize].starts_with("prelude.")).collect()
}

fn verify(trace: &[u32]) {
    let grammar = Sequitur::grammar(trace);
    assert!(expansion(&grammar, 0) == trace, "expansion gives back the trace");
    let mut uses = vec![0; grammar.len()];
    let mut digrams: HashMap<(u32, u32), (usize, usize)> = HashMap::new();
    for (rule, body) in grammar.iter().enumerate() {
        assert!(rule == 0 || body.len() >= 2);
        rules(body).for_each(|r| uses[r] += 1);
        for (at, pair) in body.windows(2).enumerate() {
            if let Some((r, a)) = digrams.insert((pair[0], pair[1]), (rule, at)) {
                assert!(r == rule && a + 1 == at, "digram {pair:?} is in rule {r} at {a} and rule {rule} at {at}");
            }
        }
    }
    assert!(uses.iter().skip(1).all(|n| *n >= 2), "every rule is used twice");
}

fn test() {
    let mut seed = 1u64;
    let mut random = |below: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % below) as u32 };
    for round in 0..200_000 {
        let (length, letters) = (random(if round % 100 == 0 { 3000 } else { 40 }), 1 + u64::from(random(5)));
        verify(&(0..length).map(|_| random(letters)).collect::<Vec<_>>());
    }
    let (mut a, mut b) = (vec![0], vec![0, 1]);
    for _ in 0..22 { (a, b) = (b.clone(), [b, a].concat()) }
    verify(&b);
    let grammar = Sequitur::grammar(&[1, 2].repeat(1024));
    assert!(top(&grammar, 20, u64::MAX).iter().map(|t| t.gain).sum::<u64>() == 2048);
    println!("digrams are unique, rules are used twice, expansions match: 200,000 random strings and a Fibonacci word of {}", b.len());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "test" { return test() }
    let (mut ids, mut names) = (HashMap::new(), Vec::new());
    let trace = read(&args[1], &mut ids, &mut names);
    let other = args.get(2).filter(|a| *a != "-").map(|path| read(path, &mut ids, &mut names));
    let grammar = Sequitur::grammar(&trace);
    if trace.len() < 3_000_000 { verify(&trace) }
    let size: usize = grammar.iter().map(Vec::len).sum();
    println!("trace {} distinct {} rules {} size {size}", trace.len(), names.len(), grammar.len() - 1);
    let known: Option<HashSet<(usize, u64)>> = other.as_ref().map(|other| {
        let g = Sequitur::grammar(other);
        (1..g.len()).map(|r| expansion(&g, r)).map(|e| (e.len(), hash(&e))).collect()
    });
    if let Some(known) = &known {
        let kept = (1..grammar.len()).map(|r| expansion(&grammar, r)).filter(|e| known.contains(&(e.len(), hash(e)))).count();
        println!("  survive the other input: {kept} of {} rules ({:.0}%)", grammar.len() - 1, 100.0 * kept as f64 / (grammar.len() - 1) as f64);
    }
    for limit in [u64::MAX, 256] {
        let chosen = top(&grammar, 20, limit);
        let gain: u64 = chosen.iter().map(|t| t.gain).sum();
        let pieces: Vec<Vec<u32>> = chosen.iter().map(|t| expansion(&grammar, t.rule)).collect();
        let (own, own_bails) = replay(&pieces, &trace);
        print!("  {} rules, {}: cover {:.2}% as {} instructions of straight code; replayed {own:.1}% bails {own_bails:.0}%", chosen.len(),
            if limit == 256 { "at most 256" } else { "any length" }, 100.0 * gain as f64 / trace.len() as f64, pieces.iter().map(Vec::len).sum::<usize>());
        if let (Some(other), Some(known)) = (&other, &known) {
            let (theirs, bails) = replay(&pieces, other);
            let kept = pieces.iter().filter(|e| known.contains(&(e.len(), hash(e)))).count();
            print!("; other input: {kept} of {} are rules there too, replayed {theirs:.1}% bails {bails:.0}%", pieces.len());
        }
        println!();
        if args.last().unwrap() != "rules" { continue }
        for (t, piece) in chosen.iter().zip(&pieces) {
            let p = period(piece);
            let lines: Vec<&str> = piece[..p].iter().map(|v| names[*v as usize].split('\t').nth(1).unwrap()).collect();
            let mut spans: Vec<&str> = Vec::new();
            for line in lines { if spans.last() != Some(&line) { spans.push(line) } }
            let functions: HashSet<&str> = piece.iter().map(|v| names[*v as usize].split('@').next().unwrap()).collect();
            println!("    adds {:6.2}% length {:8} x{:<8} period {p:7} functions {} lines {}{}", 100.0 * t.gain as f64 / trace.len() as f64,
                t.length, t.times, functions.len(), spans[..spans.len().min(24)].join(" "), if spans.len() > 24 { " ..." } else { "" });
        }
    }
}
