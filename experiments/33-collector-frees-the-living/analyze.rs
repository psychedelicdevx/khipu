use std::collections::{BTreeMap, HashMap, HashSet};

const ALL: u32 = u32::MAX;
const NONE: u32 = u32::MAX;
const BORN: u32 = 1;
const DIED: u32 = 2;
const SIZE: u32 = 3;
const READ: u32 = 4;
const WRITE: u32 = 5;
const GREAD: u32 = 6;
const GWRITE: u32 = 7;
const ENTER: u32 = 8;
const LEAVE: u32 = 9;
const INPUT: u32 = 10;
const OUTPUT: u32 = 11;
const PART: u32 = 12;
const ROOM: u32 = 13;
const KINDS: [&str; 9] = [
    "string", "bytes", "list", "record", "closure", "struct", "enum", "struct type", "cell",
];
const CELL: u8 = 8;
const RECORD: u64 = 16;
const STUB: u64 = 32;

type Event = [u32; 4];
type Price = (u64, u64, Vec<(u32, u32)>);

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Pure,
    Input,
    Effect,
    Changed,
}

struct Act {
    start: u32,
    end: u32,
    parent: u32,
    name: u32,
    native: bool,
    args: u32,
}

#[derive(Clone)]
struct Maker {
    key: u64,
    state: State,
    inputs: Vec<u32>,
    record: u64,
    work: u64,
    start: u32,
}

#[derive(Default)]
struct Thing {
    birth: u32,
    kind: u8,
    copied: bool,
    alive: bool,
    size: u32,
    room: u32,
    act: u32,
    written: u32,
    whole: u32,
}

struct Heap {
    events: Vec<Event>,
    peak: u32,
    things: Vec<Thing>,
    acts: Vec<Act>,
    slots: HashMap<(u32, u32), u32>,
    globals: HashMap<(u32, u32), u32>,
    parts: HashMap<u32, Vec<u32>>,
    seen: HashMap<u32, Maker>,
    levels: HashMap<u32, u32>,
    prices: HashMap<(u32, u32), Price>,
}

impl Heap {
    fn load(path: &str) -> Heap {
        let bytes = std::fs::read(path).expect("a trace");
        let events: Vec<Event> = bytes
            .chunks_exact(16)
            .map(|c| std::array::from_fn(|i| u32::from_le_bytes(c[i * 4..i * 4 + 4].try_into().unwrap())))
            .collect();
        drop(bytes);
        let count = events.iter().filter(|e| e[0] == BORN).count() + 1;
        let mut sizes = vec![0u32; count];
        let (mut now, mut most, mut peak) = (0u64, 0u64, 0usize);
        for (at, e) in events.iter().enumerate() {
            match e[0] {
                SIZE => {
                    now = now + u64::from(e[2]) - u64::from(sizes[e[1] as usize]);
                    sizes[e[1] as usize] = e[2];
                    if now > most {
                        (most, peak) = (now, at);
                    }
                }
                DIED => now -= u64::from(std::mem::take(&mut sizes[e[1] as usize])),
                _ => {}
            }
        }
        sizes.fill(0);
        let (first, mut held) = (peak, 0);
        for at in 0..events.len() {
            let id = events[at][1] as usize;
            match events[at][0] {
                SIZE => {
                    held = held + u64::from(events[at][2]) - u64::from(sizes[id]);
                    sizes[id] = events[at][2];
                }
                DIED => held -= u64::from(std::mem::take(&mut sizes[id])),
                _ => {}
            }
            if at > first && held * 100 >= most * 99 {
                peak = at;
            }
        }
        let mut heap = Heap {
            events,
            peak: peak as u32,
            things: (0..count).map(|_| Thing::default()).collect(),
            acts: Vec::new(),
            slots: HashMap::new(),
            globals: HashMap::new(),
            parts: HashMap::new(),
            seen: HashMap::new(),
            levels: HashMap::new(),
            prices: HashMap::new(),
        };
        heap.replay();
        heap
    }

    fn replay(&mut self) {
        let mut stack: Vec<u32> = Vec::new();
        for at in 0..=self.peak {
            let [kind, a, b, _] = *self.events.get(at as usize).unwrap_or(&[0; 4]);
            match kind & 0xff {
                BORN => {
                    self.things[a as usize] = Thing {
                        birth: at,
                        kind: b as u8,
                        copied: b >> 8 != 0,
                        alive: true,
                        act: *stack.last().unwrap_or(&NONE),
                        ..Thing::default()
                    };
                }
                DIED => self.things[a as usize].alive = false,
                SIZE => self.things[a as usize].size = b,
                ROOM => self.things[a as usize].room = b,
                WRITE => {
                    let thing = &mut self.things[a as usize];
                    thing.written = at;
                    if b == ALL {
                        thing.whole = at;
                    } else {
                        self.slots.insert((a, b), at);
                    }
                }
                GWRITE => {
                    self.globals.insert((a, b), at);
                }
                ENTER => {
                    self.acts.push(Act {
                        start: at,
                        end: NONE,
                        parent: *stack.last().unwrap_or(&NONE),
                        name: a,
                        native: kind >> 8 != 0,
                        args: b,
                    });
                    stack.push(self.acts.len() as u32 - 1);
                }
                LEAVE => {
                    if let Some(act) = stack.pop() {
                        self.acts[act as usize].end = at;
                    }
                }
                PART => self.parts.entry(a).or_default().push(b),
                _ => {}
            }
        }
    }

    fn time(&self, at: u32) -> u64 {
        u64::from(self.events[at as usize][3].wrapping_sub(self.events[0][3]))
    }

    fn total(&self) -> u64 {
        self.time(self.peak).max(1)
    }

    fn scan(&self, start: u32, end: u32, strict: bool) -> (State, Vec<u32>, u64) {
        let (mut state, mut inputs, mut variables) = (State::Pure, HashSet::new(), HashMap::new());
        for at in start + 1..end {
            let [kind, a, b, _] = self.events[at as usize];
            let older = || self.things[a as usize].birth < start;
            match kind & 0xff {
                INPUT => return (State::Input, Vec::new(), 0),
                OUTPUT if strict && state == State::Pure => state = State::Effect,
                GWRITE if strict && state == State::Pure => state = State::Effect,
                WRITE if strict && state == State::Pure && older() => state = State::Effect,
                GREAD => {
                    let later = self.globals.get(&(a, b)).is_some_and(|w| *w > start);
                    variables.insert((true, a, b), later);
                }
                READ if state == State::Pure && older() => {
                    let thing = &self.things[a as usize];
                    if thing.kind == CELL {
                        variables.insert((false, a, 0), thing.written > start);
                        continue;
                    }
                    let changed = thing.whole > start
                        || if b == ALL {
                            thing.written > start
                        } else {
                            self.slots.get(&(a, b)).is_some_and(|w| *w > start)
                        };
                    if changed {
                        state = State::Changed;
                        if !strict {
                            return (state, Vec::new(), 0);
                        }
                    }
                    inputs.insert(a);
                }
                PART if b != 0 && self.things[b as usize].birth < start => {
                    inputs.insert(b);
                }
                _ => {}
            }
        }
        let cost = 16 * variables.values().filter(|later| **later).count() as u64;
        let mut inputs: Vec<u32> = inputs.into_iter().collect();
        inputs.sort_unstable();
        (state, inputs, cost)
    }

    fn makers(&mut self, v: u32) -> Vec<Maker> {
        let (birth, written, mut act, kind, size) = {
            let t = &self.things[v as usize];
            (t.birth, t.written, t.act, t.kind, t.size)
        };
        let mut out = Vec::new();
        if act != NONE && !self.acts[act as usize].native && written == 0 {
            let parts = self.parts.get(&v).cloned().unwrap_or_default();
            let count = (parts.len() as u64).max(1);
            let mut inputs: Vec<u32> = parts.into_iter().filter(|p| *p != 0).collect();
            inputs.dedup();
            out.push(Maker {
                key: u64::from(v) | 1 << 40,
                state: State::Pure,
                inputs,
                record: RECORD + 16 * count,
                work: 1 + count + if kind == 0 { u64::from(size) - 48 } else { 0 },
                start: birth,
            });
        }
        while act != NONE {
            let (start, end, parent, args) = {
                let a = &self.acts[act as usize];
                (a.start, a.end, a.parent, a.args)
            };
            if end == NONE {
                break;
            }
            if written <= end {
                if !self.seen.contains_key(&act) {
                    let (state, inputs, variables) = self.scan(start, end, true);
                    let made = Maker {
                        key: u64::from(act),
                        state,
                        inputs,
                        record: RECORD + 16 * u64::from(args) + variables,
                        work: self.time(end) - self.time(start),
                        start,
                    };
                    self.seen.insert(act, made);
                }
                out.push(self.seen[&act].clone());
            }
            act = parent;
        }
        out
    }

    fn need(&mut self, maker: &Maker) -> u32 {
        let mut most = 0;
        for input in &maker.inputs {
            if !self.things[*input as usize].alive {
                most = most.max(self.level(*input));
            }
        }
        most.saturating_add(1)
    }

    fn level(&mut self, v: u32) -> u32 {
        if let Some(level) = self.levels.get(&v) {
            return *level;
        }
        let mut least = NONE;
        for maker in self.makers(v) {
            if maker.state == State::Pure {
                least = least.min(self.need(&maker));
            }
        }
        self.levels.insert(v, least);
        least
    }

    fn pick(&mut self, v: u32, limit: u32, outer: bool, keep: bool) -> Option<Maker> {
        let mut found = None;
        for maker in self.makers(v) {
            if maker.state == State::Pure && (keep || (self.need(&maker) != NONE && self.need(&maker) <= limit)) {
                if !outer {
                    return Some(maker);
                }
                found = Some(maker);
            }
        }
        found
    }

    fn limit(&mut self, v: u32, limit: u32, allowed: &mut HashMap<u32, u32>) {
        if self.things[v as usize].alive {
            let held = allowed.entry(v).or_insert(NONE);
            *held = (*held).min(limit);
        } else if let Some(maker) = self.pick(v, limit, false, false) {
            for input in maker.inputs {
                self.limit(input, less(limit), allowed);
            }
        }
    }

    fn together(&mut self, order: &[u32], depth: u32, outer: bool, down: bool) -> HashSet<u32> {
        let mut dropped = HashSet::new();
        if down {
            let mut allowed = HashMap::new();
            for v in order.iter().rev() {
                let limit = (*allowed.get(v).unwrap_or(&NONE)).min(depth);
                if limit == 0 {
                    continue;
                }
                if let Some(maker) = self.pick(*v, limit, outer, false) {
                    dropped.insert(*v);
                    for input in maker.inputs {
                        self.limit(input, less(limit), &mut allowed);
                    }
                }
            }
            return dropped;
        }
        let mut levels: HashMap<u32, u32> = HashMap::new();
        for v in order {
            if let Some(maker) = self.pick(*v, depth, outer, false) {
                let mut level = 1;
                for input in &maker.inputs {
                    let below = if self.things[*input as usize].alive {
                        *levels.get(input).unwrap_or(&0)
                    } else {
                        self.level(*input)
                    };
                    level = level.max(below.saturating_add(1));
                }
                if level != NONE && level <= depth {
                    levels.insert(*v, level);
                    dropped.insert(*v);
                }
            }
        }
        dropped
    }

    fn price(&mut self, v: u32, limit: u32) -> Price {
        if let Some(price) = self.prices.get(&(v, limit)) {
            return price.clone();
        }
        let mut best = (u64::from(self.things[v as usize].size), 0, Vec::new());
        if let Some(maker) = self.pick(v, limit, false, false).filter(|_| limit > 0) {
            let mut again = (maker.record, maker.work, Vec::new());
            for input in maker.inputs {
                if self.things[input as usize].alive {
                    again.2.push((input, less(limit)));
                } else {
                    let (price, work, held) = self.price(input, less(limit));
                    again.0 += price;
                    again.1 += work;
                    again.2.extend(held);
                }
            }
            if again.0 < best.0 {
                best = again;
            }
        }
        self.prices.insert((v, limit), best.clone());
        best
    }

    fn net(&mut self, order: &[u32], depth: u32, outer: bool) -> Net {
        let mut groups: HashMap<u64, (Maker, Vec<u32>)> = HashMap::new();
        for v in order {
            if let Some(maker) = self.pick(*v, depth, outer, true) {
                groups.entry(maker.key).or_insert_with(|| (maker, Vec::new())).1.push(*v);
            }
        }
        let mut users: HashMap<u32, u64> = HashMap::new();
        for (maker, _) in groups.values() {
            for input in &maker.inputs {
                if !self.things[*input as usize].alive {
                    *users.entry(*input).or_default() += 1;
                }
            }
        }
        let mut groups: Vec<(Maker, Vec<u32>)> = groups.into_values().collect();
        groups.sort_by_key(|(maker, _)| std::cmp::Reverse((maker.start, maker.key)));
        let mut allowed: HashMap<u32, u32> = HashMap::new();
        let mut out = Net::default();
        let mut paid: HashSet<u32> = HashSet::new();
        for (maker, members) in groups {
            let open = |v: &u32| (*allowed.get(v).unwrap_or(&NONE)).min(depth);
            let members: Vec<u32> = members.into_iter().filter(|v| open(v) > 0).collect();
            let Some(limit) = members.iter().map(open).min() else { continue };
            let bytes: u64 = members.iter().map(|v| u64::from(self.things[*v as usize].size)).sum();
            let mut shared = 0.0;
            let mut dead = Vec::new();
            for input in &maker.inputs {
                if self.things[*input as usize].alive {
                    continue;
                }
                let (price, extra, held) = self.price(*input, less(limit));
                shared += price as f64 / users[input] as f64;
                dead.push((*input, price, extra, held));
            }
            if bytes as f64 <= (maker.record + STUB) as f64 + shared {
                continue;
            }
            out.bytes += bytes;
            out.largest = out.largest.max(bytes);
            out.records += maker.record + STUB;
            out.makers += 1;
            let mut work = maker.work;
            for (input, price, extra, held) in dead {
                work += extra;
                for (deeper, limit) in held {
                    self.limit(deeper, limit, &mut allowed);
                }
                if paid.insert(input) {
                    out.inputs += price;
                }
            }
            for input in &maker.inputs {
                if self.things[*input as usize].alive {
                    let held = allowed.entry(*input).or_insert(NONE);
                    *held = (*held).min(less(limit));
                }
            }
            out.work += work;
            out.worst = out.worst.max(work);
        }
        out
    }

    fn stretches(&mut self, rest: &[u32]) -> (u64, u64, u64) {
        let (mut bytes, mut work, mut worst) = (0, 0, 0);
        for v in rest {
            let (birth, written, size) = {
                let t = &self.things[*v as usize];
                (t.birth, t.written, t.size)
            };
            if written == 0 || self.things[*v as usize].act == NONE {
                continue;
            }
            let (state, inputs, _) = self.scan(birth, written, false);
            if state == State::Pure
                && inputs.iter().all(|i| self.things[*i as usize].alive || self.level(*i) != NONE)
            {
                let cost = self.time(written) - self.time(birth);
                bytes += u64::from(size);
                work += cost;
                worst = worst.max(cost);
            }
        }
        (bytes, work, worst)
    }
}

#[derive(Default)]
struct Net {
    bytes: u64,
    records: u64,
    inputs: u64,
    makers: u64,
    work: u64,
    worst: u64,
    largest: u64,
}

impl Net {
    fn gain(&self) -> u64 {
        self.bytes.saturating_sub(self.records + self.inputs)
    }
}

fn less(limit: u32) -> u32 {
    if limit == NONE { NONE } else { limit.saturating_sub(1) }
}

fn report(path: &str) {
    let mut heap = Heap::load(path);
    let names: Vec<String> = std::fs::read_to_string(format!("{path}.names"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    let mut order: Vec<u32> =
        (1..heap.things.len() as u32).filter(|v| heap.things[*v as usize].alive).collect();
    order.sort_by_key(|v| heap.things[*v as usize].birth);
    let size = |heap: &Heap, v: u32| u64::from(heap.things[v as usize].size);
    let peak: u64 = order.iter().map(|v| size(&heap, *v)).sum();
    let depths = [1, 2, 4, 8, NONE];

    let mut lines: Vec<String> = Vec::new();
    for depth in depths {
        let mut alone = 0;
        for v in &order {
            if heap.level(*v) != NONE && heap.level(*v) <= depth {
                alone += size(&heap, *v);
            }
        }
        let mut together = 0;
        for (outer, down) in [(true, true), (false, true), (true, false), (false, false)] {
            let dropped = heap.together(&order, depth, outer, down);
            together = together.max(dropped.iter().map(|v| size(&heap, *v)).sum());
        }
        let (a, b) = (heap.net(&order, depth, true), heap.net(&order, depth, false));
        let (best, policy) = if a.gain() >= b.gain() { (a, "outer") } else { (b, "inner") };
        let name = if depth == NONE { "all".to_string() } else { depth.to_string() };
        lines.push(format!(
            "\"{name}\": {{\"alone\": {alone}, \"together\": {together}, \"net\": {}, \"dropped\": {}, \"records\": {}, \"inputs\": {}, \"makers\": {}, \"work\": {}, \"worst\": {}, \"largest\": {}, \"policy\": \"{policy}\"}}",
            best.gain(), best.bytes, best.records, best.inputs, best.makers, best.work, best.worst, best.largest
        ));
    }

    let mut groups: BTreeMap<&str, u64> = BTreeMap::new();
    let mut origins: HashMap<(String, &str, &str), (u64, u64)> = HashMap::new();
    let mut rest = Vec::new();
    let mut kept: HashSet<u64> = HashSet::new();
    let mut every = 0;
    for v in &order {
        let makers = heap.makers(*v);
        let thing = &heap.things[*v as usize];
        let (copied, act, kind, bytes) = (thing.copied, thing.act, thing.kind, u64::from(thing.size));
        let place = if act == NONE { "outside".to_string() } else { names[heap.acts[act as usize].name as usize].clone() };
        let group = if heap.level(*v) != NONE {
            "computable"
        } else if copied && act == NONE {
            "copied"
        } else if act == NONE {
            "input"
        } else if makers.is_empty() {
            "changed"
        } else if makers.iter().all(|m| m.state == State::Input) {
            "input"
        } else if makers.iter().any(|m| m.state == State::Pure) {
            "other: input gone"
        } else {
            "other"
        };
        if group != "computable" {
            rest.push(*v);
        }
        *groups.entry(group).or_default() += bytes;
        let row = origins.entry((place, KINDS[kind as usize], group)).or_default();
        row.0 += 1;
        row.1 += bytes;
        let first = makers.first().map_or((u64::from(*v) | 1 << 41, 32), |m| (m.key, m.record));
        if kept.insert(first.0) {
            every += first.1;
        }
    }
    let room: u64 = order.iter().map(|v| u64::from(heap.things[*v as usize].room)).sum();
    let blocks: u64 = order
        .iter()
        .map(|v| &heap.things[*v as usize])
        .filter(|t| t.kind == 0)
        .map(|t| {
            let text = t.size - t.room - 48;
            u64::from(t.size - t.room - (16 + text))
        })
        .sum();
    let (stretch, stretch_work, stretch_worst) = heap.stretches(&rest);
    let mut origins: Vec<_> = origins.into_iter().collect();
    origins.sort_by_key(|(_, row)| std::cmp::Reverse(row.1));
    let origins: Vec<String> = origins
        .iter()
        .take(12)
        .map(|((place, kind, group), (count, bytes))| format!("[\"{place}\", \"{kind}\", \"{group}\", {count}, {bytes}]"))
        .collect();
    let groups: Vec<String> = groups.iter().map(|(name, bytes)| format!("\"{name}\": {bytes}")).collect();
    println!(
        "{{\"peak\": {peak}, \"values\": {}, \"events\": {}, \"total\": {}, \"end\": {}, \"groups\": {{{}}}, \"depth\": {{{}}}, \"every_record\": {every}, \"room\": {room}, \"blocks\": {blocks}, \"stretch\": {{\"bytes\": {stretch}, \"work\": {stretch_work}, \"worst\": {stretch_worst}}}, \"origins\": [{}]}}",
        order.len(), heap.events.len(), heap.total(), heap.time(heap.events.len() as u32 - 1), groups.join(", "), lines.join(", "), origins.join(", ")
    );
}

fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    std::thread::Builder::new()
        .stack_size(4 << 30)
        .spawn(move || paths.iter().for_each(|path| report(path)))
        .expect("a thread")
        .join()
        .expect("the count ends");
}
