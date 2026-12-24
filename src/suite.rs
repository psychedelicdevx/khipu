use std::collections::HashSet;
use std::fmt::Display;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};

use crate::checker::Files;
use crate::error::{self, Error};
use crate::interpreter::Interpreter;
use crate::parser::{Block, Expr, Parser, Stmt, Test};
use crate::property::{Cost, Measured, Outcome};
use crate::{lexer, names, parser, property, task};

pub const USAGE: &str = "usage: khipu test [--only <text>] [--slowest] [--jobs <number>] [--update] [--record <folder>] [<file.kp> or <folder>]...";
const AFTER_A_TEST: Duration = Duration::from_secs(1);
const FOR_THE_KNOWN: Duration = Duration::from_millis(50);
const FOR_THE_REST: Duration = Duration::from_secs(1);
const LINES_AHEAD: usize = 10_000;
const SLOWEST: usize = 10;
const RUNS_TO_RECORD: usize = 20;
const TIME_TO_RECORD: Duration = Duration::from_secs(10);
const TO_ERRORS: char = '\u{1}';
const TALLY: char = '\u{2}';

#[derive(Clone, Default)]
struct Options {
    places: Vec<String>,
    only: Option<String>,
    slowest: bool,
    jobs: Option<usize>,
    update: bool,
    record: Option<String>,
    parent: Option<u32>,
    tape: Option<String>,
    nth: Option<usize>,
}

impl Options {
    fn read(words: &[String]) -> Result<Options, String> {
        let mut options = Options::default();
        let mut words = words.iter();
        while let Some(word) = words.next() {
            let mut value = |needs: &str| {
                let next = words.next().filter(|value| !value.is_empty());
                next.cloned().ok_or_else(|| format!("{word} needs {needs}"))
            };
            match word.as_str() {
                "--only" => options.only = Some(value("a part of a test's name")?),
                "--slowest" => options.slowest = true,
                "--jobs" => {
                    let jobs = value("a number of files")?;
                    let jobs = jobs.parse().ok().filter(|jobs| *jobs > 0);
                    options.jobs =
                        Some(jobs.ok_or("--jobs needs a whole number from 1".to_string())?);
                }
                "--update" => options.update = true,
                "--record" => options.record = Some(value("a folder, such as tapes")?),
                "--tape" => options.tape = Some(value("a file")?),
                "--nth" => options.nth = value("a number")?.parse().ok(),
                "--part" => options.parent = value("a process")?.parse().ok(),
                "--color" => error::set_color(true),
                flag if flag.starts_with('-') => return Err(USAGE.to_string()),
                place => options.places.push(place.to_string()),
            }
        }
        Ok(options)
    }

    fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|only| name.contains(only))
    }

    fn passed_on(&self) -> Result<Vec<String>, String> {
        let mut words = Vec::new();
        if error::json() {
            words.push("--json".to_string());
        }
        if let Some(given) = crate::allow::given() {
            words.extend(["--allow".to_string(), given?]);
        }
        words.extend(["test".to_string(), "--part".to_string()]);
        words.push(std::process::id().to_string());
        if error::color() {
            words.push("--color".to_string());
        }
        if let Some(only) = &self.only {
            words.extend(["--only".to_string(), only.clone()]);
        }
        if self.update {
            words.push("--update".to_string());
        }
        Ok(words)
    }
}

fn parse(source: &str) -> Result<Block, Error> {
    if source == crate::stdlib::PRELUDE {
        lexer::lex_prelude(source).and_then(|tokens| Parser::new(tokens).parse_program())
    } else {
        Parser::parse(source)
    }
}

fn has_tests(source: &str, options: &Options) -> bool {
    let Ok(program) = parse(source) else {
        return true;
    };
    let titles = program.iter().filter_map(|(_, stmt)| match stmt {
        Stmt::Test(test @ (Test::Block { .. } | Test::Example(_)), _) => Some(test.title()),
        _ => None,
    });
    titles.into_iter().any(|title| options.wants(title))
        || property::checked(&program)
            .iter()
            .any(|name| options.wants(name))
}

fn files(options: &Options) -> Result<Vec<String>, String> {
    let read = |path: &str| {
        std::fs::read_to_string(path).map_err(|reason| format!("could not read {path}: {reason}"))
    };
    let mut found = Vec::new();
    let mut whole = |folder: &Path| -> Result<(), String> {
        for path in names::programs(folder)? {
            let path = names::shown(&path);
            if has_tests(&read(&path)?, options) {
                found.push(path);
            }
        }
        Ok(())
    };
    if options.places.is_empty() {
        let here = Path::new(".").canonicalize().unwrap_or_default();
        whole(&names::root(&here))?;
    }
    for place in &options.places {
        if Path::new(place).is_dir() {
            let folder = Path::new(place).canonicalize().unwrap_or_default();
            whole(&folder)?;
        }
    }
    for place in &options.places {
        if !Path::new(place).is_dir() {
            let source = read(place)?;
            if options.only.is_none() || has_tests(&source, options) {
                found.push(place.clone());
            }
        }
    }
    let mut seen = HashSet::new();
    found.retain(|path| seen.insert(path.clone()));
    if found.is_empty() {
        return Err(match &options.only {
            Some(only) => format!("no test has '{only}' in its name"),
            None => "there are no tests here; write one as test \"name\" { ... }".to_string(),
        });
    }
    Ok(found)
}

#[derive(Default)]
struct Tally {
    passed: usize,
    failed: usize,
    unimplemented: usize,
    times: Vec<(f64, String)>,
    broken: Vec<(usize, String)>,
}

impl Tally {
    fn to_json(&self) -> Json {
        json!({
            "passed": self.passed,
            "failed": self.failed,
            "unimplemented": self.unimplemented,
            "times": self.times,
            "broken": self.broken,
        })
    }

    fn read(line: &Json) -> Option<Tally> {
        let count = |name: &str| line[name].as_u64().map(|count| count as usize);
        let times = line["times"].as_array()?.iter();
        let broken = line["broken"].as_array()?.iter();
        Some(Tally {
            passed: count("passed")?,
            failed: count("failed")?,
            unimplemented: count("unimplemented")?,
            times: times
                .map(|time| Some((time[0].as_f64()?, time[1].as_str()?.to_string())))
                .collect::<Option<_>>()?,
            broken: broken
                .map(|test| Some((test[0].as_u64()? as usize, test[1].as_str()?.to_string())))
                .collect::<Option<_>>()?,
        })
    }

    fn add(&mut self, path: &str, more: Tally) {
        self.passed += more.passed;
        self.failed += more.failed;
        self.unimplemented += more.unimplemented;
        let times = more.times.into_iter();
        self.times
            .extend(times.map(|(took, title)| (took, format!("{path}: {title}"))));
    }
}

enum Item {
    Out(String),
    Err(String),
    End(Tally),
}

pub fn run(words: &[String]) -> i32 {
    let options = match Options::read(words) {
        Ok(options) => options,
        Err(message) => {
            complain(&message);
            return 2;
        }
    };
    if options.parent.is_some() {
        return part(&options);
    }
    if let Some(Err(reason)) = options.record.as_ref().map(std::fs::create_dir_all) {
        let folder = options.record.unwrap_or_default();
        complain(&format!("cannot write {folder}: {reason}"));
        return 1;
    }
    let started = files(&options).and_then(|files| Ok((files, options.passed_on()?)));
    let (files, words) = match started {
        Ok(started) => started,
        Err(message) => {
            complain(&message);
            return 1;
        }
    };
    let cores = thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let jobs = options.jobs.unwrap_or(cores).min(files.len());
    let (senders, receivers): (Vec<_>, Vec<Receiver<Item>>) =
        files.iter().map(|_| sync_channel(LINES_AHEAD)).unzip();
    let next = AtomicUsize::new(0);
    let mut all = Tally::default();
    thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| {
                while let at = next.fetch_add(1, Ordering::Relaxed)
                    && at < files.len()
                {
                    let tally = test_apart(&words, &files[at], files.len() == 1, &senders[at]);
                    if let Some(folder) = &options.record {
                        record_again(&words, &files[at], folder, &tally.broken, &senders[at]);
                    }
                    let _ = senders[at].send(Item::End(tally));
                }
            });
        }
        for (path, items) in files.iter().zip(receivers) {
            for item in items {
                match item {
                    Item::Out(line) => println!("{line}"),
                    Item::Err(line) => eprintln!("{line}"),
                    Item::End(tally) => {
                        all.add(path, tally);
                        break;
                    }
                }
            }
        }
    });
    summary(&all, &options);
    i32::from(all.failed > 0)
}

fn complain(message: &str) {
    if error::json() || message.starts_with("usage: ") || message.starts_with("could not read ") {
        eprintln!("{}", error::plain(message));
    } else {
        eprintln!("error: {message}");
    }
}

pub fn replay(recorded: &crate::record::Recorded, test: usize) -> i32 {
    let options = Options {
        nth: Some(test),
        ..Options::default()
    };
    let tally = Trial {
        path: &recorded.path,
        source: &recorded.source,
        options: &options,
    }
    .run();
    summary(&tally, &options);
    i32::from(tally.failed > 0)
}

fn record_again(
    words: &[String],
    path: &str,
    folder: &str,
    broken: &[(usize, String)],
    items: &SyncSender<Item>,
) {
    let slug = |text: &str| -> String {
        let plain = |c: char| if c.is_alphanumeric() { c } else { '-' };
        let text: String = text.chars().map(plain).take(60).collect();
        text.trim_matches('-').to_string()
    };
    let mut names = HashSet::new();
    for (nth, title) in broken {
        let mut name = slug(&format!("{}-{title}", path.trim_end_matches(".kp")));
        if !names.insert(name.clone()) {
            name = format!("{name}-{nth}");
        }
        let place = Path::new(folder).join(format!("{name}.tape"));
        let place = place.display().to_string();
        let began = Instant::now();
        let mut runs = 0;
        let mut failed = false;
        while !failed && runs < RUNS_TO_RECORD && began.elapsed() < TIME_TO_RECORD {
            runs += 1;
            failed = !passes_again(words, path, *nth, &place);
        }
        if !failed {
            let _ = std::fs::remove_file(&place);
        }
        let _ = items.send(Item::Out(if error::json() {
            let place = failed.then_some(place);
            json!({ "file": path, "test": title, "recording": place, "runs": runs }).to_string()
        } else if failed {
            format!("  recorded: khipu replay {place}")
        } else {
            format!("  not recorded: '{title}' passed {runs} times when it was run again")
        }));
    }
}

fn passes_again(words: &[String], path: &str, nth: usize, place: &str) -> bool {
    let Ok(khipu) = std::env::current_exe() else {
        return true;
    };
    let nth = nth.to_string();
    let child = Command::new(khipu)
        .args(words)
        .args(["--nth", &nth, "--tape", place, path])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return true;
    };
    let mut passed = false;
    if let Some(printed) = child.stdout.take() {
        lines(printed, |line| {
            let Some((_, held)) = line.split_once(TALLY) else {
                return true;
            };
            let tally = serde_json::from_str(held).ok();
            passed = tally
                .as_ref()
                .and_then(Tally::read)
                .is_some_and(|tally| tally.failed == 0);
            false
        });
    }
    let _ = child.wait();
    passed
}

fn summary(all: &Tally, options: &Options) {
    let mut slowest: Vec<&(f64, String)> = all.times.iter().collect();
    slowest.sort_by(|a, b| b.0.total_cmp(&a.0));
    slowest.truncate(if options.slowest { SLOWEST } else { 0 });
    if error::json() {
        let mut line = json!({
            "passed": all.passed,
            "failed": all.failed,
            "unimplemented": all.unimplemented,
        });
        if options.slowest {
            line["slowest"] = slowest
                .iter()
                .map(|(took, name)| json!({ "test": name, "ms": took }))
                .collect();
        }
        println!("{line}");
        return;
    }
    if !slowest.is_empty() {
        println!("\nslowest:");
    }
    for (took, name) in slowest {
        println!("  {took:>9.1} ms  {name}");
    }
    let unimplemented = match all.unimplemented {
        0 => String::new(),
        count => format!(", {count} unimplemented"),
    };
    println!(
        "\n{} passed, {} failed{unimplemented}",
        all.passed, all.failed
    );
}

fn test_apart(words: &[String], path: &str, alone: bool, items: &SyncSender<Item>) -> Tally {
    let started = std::env::current_exe().and_then(|khipu| {
        Command::new(khipu)
            .args(words)
            .arg(path)
            .stdin(if alone {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    });
    let ended_early = |how: String| {
        let message = format!("{path}: the tests ended early, {how}");
        let _ = items.send(if error::json() {
            let error = json!({ "kind": "error", "message": message });
            let line = json!({ "file": path, "test": null, "passed": false, "error": error });
            Item::Out(line.to_string())
        } else {
            Item::Err(format!("error: {message}"))
        });
        Tally {
            failed: 1,
            ..Tally::default()
        }
    };
    let mut child = match started {
        Ok(child) => child,
        Err(error) => return ended_early(format!("khipu could not be started: {error}")),
    };
    let (Some(printed), Some(errors)) = (child.stdout.take(), child.stderr.take()) else {
        unreachable!("both are piped")
    };
    let (done, rest) = channel::<()>();
    let others = items.clone();
    thread::spawn(move || {
        lines(errors, |line| others.send(Item::Err(line)).is_ok());
        drop(done);
    });
    let mut tally = None;
    lines(printed, |line| {
        let Some(at) = line.find([TO_ERRORS, TALLY]) else {
            return items.send(Item::Out(line)).is_ok();
        };
        let (before, marked) = line.split_at(at);
        let Ok(held) = serde_json::from_str::<Json>(&marked[1..]) else {
            return items.send(Item::Out(line)).is_ok();
        };
        if !before.is_empty() {
            let _ = items.send(Item::Out(before.to_string()));
        }
        if marked.starts_with(TALLY) {
            tally = Tally::read(&held);
            return false;
        }
        let text = held.as_str().unwrap_or_default().to_string();
        items.send(Item::Err(text)).is_ok()
    });
    let status = child.wait();
    let _ = rest.recv_timeout(FOR_THE_REST);
    tally.unwrap_or_else(|| {
        ended_early(match status.map(|status| status.code()) {
            Ok(Some(code)) => format!("with status {code}"),
            _ => "by a signal".to_string(),
        })
    })
}

fn lines(source: impl Read, mut each: impl FnMut(String) -> bool) {
    let mut source = BufReader::new(source);
    let mut line = Vec::new();
    while source
        .read_until(b'\n', &mut line)
        .is_ok_and(|read| read > 0)
    {
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        if !each(String::from_utf8_lossy(&line).into_owned()) {
            return;
        }
        line.clear();
    }
}

#[cfg(unix)]
fn end_with(parent: u32) {
    thread::spawn(move || {
        while std::os::unix::process::parent_id() == parent {
            thread::sleep(Duration::from_millis(200));
        }
        std::process::exit(1);
    });
}

#[cfg(not(unix))]
fn end_with(_: u32) {}

fn part(options: &Options) -> i32 {
    if let Some(parent) = options.parent {
        end_with(parent);
    }
    let Some(path) = options.places.first() else {
        return 2;
    };
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(reason) => {
            eprintln!(
                "{}",
                error::plain(&format!("could not read {path}: {reason}"))
            );
            return 1;
        }
    };
    if let Some(place) = &options.tape
        && let Err(message) = crate::record::start(place, path, &source, options.nth)
    {
        complain(&message);
        return 1;
    }
    crate::snapshot::beside(path, options.update);
    let tally = Trial {
        path,
        source: &source,
        options,
    }
    .run();
    crate::log::settle(Duration::from_secs(1));
    println!("{TALLY}{}", tally.to_json());
    0
}

struct Trial<'a> {
    path: &'a str,
    source: &'a str,
    options: &'a Options,
}

impl Trial<'_> {
    fn out(&self, text: impl Display) {
        crate::log::catch_up();
        println!("{text}");
    }

    fn err(&self, text: &str) {
        crate::log::catch_up();
        if self.options.parent.is_some() {
            println!("{TO_ERRORS}{}", json!(text));
        } else {
            eprintln!("{text}");
        }
    }

    fn run(&self) -> Tally {
        let (path, json) = (self.path, error::json());
        let mut tally = Tally::default();
        task::set_program(path, self.source);
        let program = match parse(self.source) {
            Ok(program) => program,
            Err(error) => {
                self.failed(None, &error, None);
                tally.failed += 1;
                return tally;
            }
        };
        let unwritten = parser::unwritten_functions(&program);
        let whole = program.clone();
        let (tests, setup): (Vec<_>, Vec<_>) = program
            .into_iter()
            .partition(|(_, stmt)| matches!(stmt, Stmt::Test(..)));
        let mut interpreter = Interpreter::beside(Files::of(Path::new(path)));
        task::keep_failures(task::next_id());
        crate::http::skip_serving(true);
        let ran = interpreter.run(&setup);
        crate::http::skip_serving(false);
        if let Err(error) = ran {
            let error = task::failures().into_iter().next().unwrap_or(error);
            self.failed(None, &error, None);
            tally.failed += 1;
            return tally;
        }
        if !json {
            self.out(path);
        }
        for (line, name) in unwritten {
            if self.options.nth.is_some() || !self.options.wants(&name) {
                continue;
            }
            tally.unimplemented += 1;
            if json {
                self.out(
                    json!({ "file": path, "function": name, "line": line, "unimplemented": true }),
                );
            } else {
                self.out(format!("  ○ {name} is unimplemented"));
            }
        }
        let mut endless = HashSet::new();
        let mut around = Around::default();
        let mut wanted = Vec::new();
        for (line, stmt) in tests {
            let Stmt::Test(test, body) = stmt else {
                unreachable!()
            };
            match test {
                Test::Before => around
                    .before
                    .extend(called(line, "before".to_string(), body)),
                Test::After => around.after.extend(called(line, "after".to_string(), body)),
                Test::Example(title) => wanted.push((line, title, None, body, false)),
                Test::Block { title, fails } => wanted.push((line, title, fails, body, true)),
            }
        }
        for (at, (line, title, fails, body, block)) in wanted.into_iter().enumerate() {
            if self.options.nth.is_some_and(|nth| nth != at) || !self.options.wants(&title) {
                continue;
            }
            let began = Instant::now();
            let failed = tally.failed;
            self.test(
                &mut interpreter,
                (line, &title, fails.as_deref(), body),
                block.then_some(&around),
                &mut endless,
                &mut tally,
            );
            let took = began.elapsed().as_secs_f64() * 1000.0;
            tally.times.push((took, title.clone()));
            if tally.failed > failed {
                tally.broken.push((at, title));
            }
        }
        if self.options.nth.is_none() {
            self.contracts(&whole, &mut interpreter, &mut tally);
        }
        for place in crate::snapshot::written() {
            if json {
                self.out(json!({ "file": path, "snapshot": place, "written": true }));
            } else {
                self.out(format!("  wrote {place}"));
            }
        }
        for error in task::failures() {
            tally.failed += 1;
            self.failed(None, &error, None);
        }
        tally
    }

    fn test(
        &self,
        interpreter: &mut Interpreter,
        (line, title, fails, body): (usize, &str, Option<&str>, Block),
        around: Option<&Around>,
        endless: &mut HashSet<Arc<str>>,
        tally: &mut Tally,
    ) {
        let (path, json) = (self.path, error::json());
        let first = task::next_id();
        let prepared = around.map_or(Ok(None), |around| interpreter.run(&around.before));
        let ready = prepared.is_ok();
        let ran =
            prepared.and_then(|_| interpreter.run(&called(line, format!("test {title}"), body)));
        let ended = ran.is_ok();
        let mut left = task::unfinished_since(first, FOR_THE_KNOWN, true);
        if left.running.iter().any(|name| !endless.contains(name)) {
            left = task::unfinished_since(first, AFTER_A_TEST - FOR_THE_KNOWN, true);
            endless.extend(left.running.iter().cloned());
        }
        let tidied = around.map_or(Ok(None), |around| interpreter.run(&around.after));
        if crate::record::on() {
            left = crate::record::ending(left);
        }
        let mut errors = task::failures();
        if let Err(error) = ran
            && (errors.is_empty() || !error.message.starts_with("deadlock:"))
        {
            errors.insert(0, error);
        }
        let any = !errors.is_empty();
        let failed = verdict(errors, fails.filter(|_| ready), line).or(tidied.err());
        let Some(error) = failed else {
            tally.passed += 1;
            if json {
                self.out(json!({ "file": path, "test": title, "passed": true }));
            } else {
                self.out(format!("  ✓ {title}"));
            }
            if ended {
                for warning in left.warnings(&format!("the test '{title}'")) {
                    self.err(&warning);
                }
            }
            return;
        };
        if let Some(needed) = error.needs() {
            if json {
                self.out(json!({ "file": path, "test": title, "passed": null, "needs": needed }));
            } else {
                self.out(format!("  ○ {title}, which needs {needed}"));
            }
            return;
        }
        tally.failed += 1;
        let expected = fails.filter(|_| any && stopped_it(&error));
        self.failed(Some(title), &error, expected);
    }

    fn contracts(&self, program: &Block, interpreter: &mut Interpreter, tally: &mut Tally) {
        let wants = |name: &str| self.options.wants(name);
        if self.source != crate::stdlib::PRELUDE {
            property::check_contracts(program, interpreter, &wants, &mut |name, outcome| {
                match outcome {
                    Outcome::Held(_) => tally.passed += 1,
                    Outcome::Broke { .. } => tally.failed += 1,
                    Outcome::Needs(_) | Outcome::Skipped(_) | Outcome::TooLong(_) => {}
                }
                self.contract_tried(name, &outcome);
            });
        }
        property::check_costs(program, interpreter, &wants, &mut |cost| {
            match cost.measured {
                Measured::Kept(_) => tally.passed += 1,
                Measured::Broke(_) => tally.failed += 1,
                Measured::Skipped(_) => {}
            }
            self.cost_measured(&cost);
        });
    }

    fn failed(&self, title: Option<&str>, error: &Error, expected: Option<&str>) {
        let (path, source) = (self.path, self.source);
        if error::json() {
            let mut line = json!({ "file": path, "test": title, "passed": false, "error": error.to_json(path, source) });
            if let Some(text) = expected {
                line["expected"] = json!(text);
            }
            self.out(line);
            return;
        }
        let Some(title) = title else {
            self.err(&error.render(path, source));
            return;
        };
        self.out(format!("  ✗ {title}"));
        let mut shown = error.render(path, source);
        if let Some(text) = expected {
            let pad = " ".repeat(error.line.to_string().len());
            shown.push_str(&format!("\n{pad} = the test should fail with {text:?}"));
        }
        self.err(&format!("{shown}\n"));
    }

    fn contract_tried(&self, name: &str, outcome: &Outcome) {
        let (path, source) = (self.path, self.source);
        if error::json() {
            let mut line = json!({ "file": path, "function": name });
            match outcome {
                Outcome::Held(calls) => {
                    line["passed"] = json!(true);
                    line["calls"] = json!(calls);
                }
                Outcome::Broke { call, error } => {
                    line["passed"] = json!(false);
                    line["call"] = json!(call);
                    line["error"] = error.to_json(path, source);
                }
                Outcome::Needs(needed) => {
                    line["passed"] = json!(null);
                    line["needs"] = json!(needed);
                }
                Outcome::Skipped(reason) => {
                    line["passed"] = json!(null);
                    line["skipped"] = json!(reason);
                }
                Outcome::TooLong(call) => {
                    line["passed"] = json!(null);
                    line["skipped"] = json!("calls run too long to test");
                    line["call"] = json!(call);
                }
            }
            self.out(line);
            return;
        }
        match outcome {
            Outcome::Held(1) => self.out(format!("  ✓ {name}: 1 random call")),
            Outcome::Held(calls) => self.out(format!("  ✓ {name}: {calls} random calls")),
            Outcome::Broke { call, error } => {
                self.out(format!("  ✗ {name}: {call}"));
                self.err(&format!("{}\n", error.render(path, source)));
            }
            Outcome::Needs(needed) => {
                self.out(format!("  ○ {name}: random calls, which needs {needed}"));
            }
            Outcome::Skipped(reason) => {
                self.out(format!("  - {name}: no random calls, {reason}"));
            }
            Outcome::TooLong(call) => self.out(format!(
                "  - {name}: calls run too long to test, such as {call}"
            )),
        }
    }

    fn cost_measured(&self, cost: &Cost) {
        let (path, source) = (self.path, self.source);
        let Cost {
            name,
            text,
            measured,
        } = cost;
        if error::json() {
            let mut line = json!({ "file": path, "function": name, "costs": text });
            match measured {
                Measured::Kept(size) => {
                    line["passed"] = json!(true);
                    line["largest"] = json!(size);
                }
                Measured::Broke(error) => {
                    line["passed"] = json!(false);
                    line["error"] = error.to_json(path, source);
                }
                Measured::Skipped(reason) => {
                    line["passed"] = json!(null);
                    line["skipped"] = json!(reason);
                }
            }
            self.out(line);
            return;
        }
        match measured {
            Measured::Kept(size) => {
                self.out(format!("  ✓ {name}: costs {text}, up to a size of {size}"));
            }
            Measured::Broke(error) => {
                self.out(format!("  ✗ {name}: costs {text}"));
                self.err(&format!("{}\n", error.render(path, source)));
            }
            Measured::Skipped(reason) => {
                self.out(format!("  - {name}: costs not measured, {reason}"));
            }
        }
    }
}

#[derive(Default)]
struct Around {
    before: Block,
    after: Block,
}

fn called(line: usize, name: String, body: Block) -> Block {
    let function = Expr::Function {
        name,
        type_params: Vec::new(),
        params: Vec::new(),
        param_types: Vec::new(),
        returns: None,
        uses: None,
        costs: None,
        body: Arc::new(body),
    };
    vec![(line, Stmt::Expr(Expr::Call(Box::new(function), Vec::new())))]
}

fn stopped_it(error: &Error) -> bool {
    error.stage.is_none() && error.needs().is_none()
}

fn verdict(errors: Vec<Error>, fails: Option<&str>, line: usize) -> Option<Error> {
    let Some(text) = fails else {
        return errors.into_iter().next();
    };
    if errors.is_empty() {
        return Some(Error::new(
            line,
            format!("the test should fail with {text:?}, but it ended without an error"),
        ));
    }
    errors
        .into_iter()
        .find(|error| !stopped_it(error) || !error.message.contains(text))
}
