mod bank;
mod blocks;
mod case;
#[path = "../../30-crash-writes-the-fix/src/inputs.rs"]
mod inputs;
mod search;
#[path = "../../30-crash-writes-the-fix/src/show.rs"]
mod show;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use blocks::World;
use case::{Case, Judge, Known, body_of, pieces, told};
use khipu::interpreter::Interpreter;
use search::search;
use serde_json::{Value as Json, json};

const MINUTE: Duration = Duration::from_secs(60);
const SHORT: Duration = Duration::from_secs(15);
const PROMISED: usize = 8;
const ROUNDS: usize = 10;
const LOOKED_AT: usize = 500;

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn once(
    case: &Case,
    answers: &[&Known],
    budget: Duration,
    wanted: &mut dyn FnMut(&str) -> bool,
) -> Json {
    let started = Instant::now();
    let mut rng = inputs::Rng::new(&case.name, 5);
    let types = case.types();
    let random: Vec<_> = (0..PROMISED)
        .map(|_| inputs::random(&mut rng, &types))
        .collect();
    let world = World::new(case, answers, &random);
    let found = search(case, &world, answers, wanted, started, budget);
    json!({
        "name": case.name,
        "body": found.body,
        "shape": found.shape,
        "size": found.size,
        "points": world.points.len(),
        "tried": found.tried,
        "kept": found.kept,
        "ms": found.time.as_millis(),
    })
}

fn judged(case: &Case, judge: &Judge, result: &mut Json) {
    if let Some(body) = result["body"].as_str() {
        let wrong = judge.told(case, body);
        result["right"] = json!(wrong.is_none());
        result["wrong"] = json!(wrong);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mode, written) = (args[0].as_str(), pieces(&read(&args[1])));
    let clauses = args.iter().any(|word| word == "clauses");
    let words: Vec<&str> = args[2..]
        .iter()
        .map(String::as_str)
        .filter(|word| *word != "clauses")
        .collect();
    if mode == "search" {
        for (name, parts) in &written {
            if words.is_empty() || words.contains(&name.as_str()) {
                let case = Case::new(name, parts, clauses);
                println!("{}", once(&case, &[], MINUTE, &mut |_| true));
            }
        }
        return;
    }
    let originals: BTreeMap<String, Vec<String>> = pieces(&read(words[0])).into_iter().collect();
    let results: Vec<Json> = words
        .get(1)
        .map(|path| {
            read(path)
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect()
        })
        .unwrap_or_default();
    for (name, parts) in &written {
        let case = Case::new(name, parts, clauses);
        let original = body_of(&originals[name][0]);
        if mode == "check" {
            let judge = Judge::new(&case, &original);
            let mut interpreter = Interpreter::new();
            let values = judge
                .random()
                .iter()
                .filter(|known| known.answer.is_ok())
                .count();
            println!(
                "{}",
                json!({
                    "name": name,
                    "passes": case.passes(&original, &mut interpreter),
                    "different_answers": judge.different_answers(),
                    "edges": judge.edges,
                    "random_values": values,
                })
            );
            continue;
        }
        let Some(mut result) = results
            .iter()
            .find(|result| result["name"] == **name)
            .cloned()
        else {
            continue;
        };
        if mode == "judge" {
            judged(&case, &Judge::new(&case, &original), &mut result);
            println!("{result}");
            continue;
        }
        if mode == "another" {
            let judge = Judge::new(&case, &original);
            let mut interpreter = Interpreter::new();
            let mut differs = |body: &str| {
                told(&case, body, &judge.random()[..LOOKED_AT], &mut interpreter).is_some()
            };
            let mut result = once(&case, &[], MINUTE, &mut differs);
            judged(&case, &judge, &mut result);
            println!("{result}");
            continue;
        }
        if result["right"] != false {
            continue;
        }
        let judge = Judge::new(&case, &original);
        if mode == "random" {
            let mut good = judge
                .random()
                .iter()
                .rev()
                .filter(|known| known.answer.is_ok());
            let all: Vec<&Known> = good.by_ref().take(16).collect();
            for count in [1, 4, 16] {
                let mut result = once(&case, &all[..count.min(all.len())], SHORT, &mut |_| true);
                judged(&case, &judge, &mut result);
                result["more"] = json!(count);
                println!("{result}");
            }
        } else if mode == "chosen" {
            let mut answers: Vec<&Known> = Vec::new();
            let mut body = result["body"].as_str().unwrap().to_string();
            for round in 1..=ROUNDS {
                let differs = |known: &[Known]| {
                    told(&case, &body, known, &mut Interpreter::new()).map(|(found, _)| {
                        known
                            .iter()
                            .position(|known| std::ptr::eq(known, found))
                            .unwrap()
                    })
                };
                let good: Option<&Known> = judge
                    .random()
                    .iter()
                    .chain(&judge.known[..judge.edges])
                    .filter(|known| known.answer.is_ok())
                    .find(|known| differs(std::slice::from_ref(known)).is_some());
                let Some(known) = good else {
                    println!(
                        "{}",
                        json!({ "name": name, "more": round, "stuck": "no value tells it apart" })
                    );
                    break;
                };
                answers.push(known);
                let mut next = once(&case, &answers, SHORT, &mut |_| true);
                judged(&case, &judge, &mut next);
                next["more"] = json!(round);
                next["asked"] = json!(format!(
                    "{} is {:?}",
                    case.shown(&known.args),
                    known.answer.as_ref().unwrap()
                ));
                println!("{next}");
                if next["right"] != false {
                    break;
                }
                body = next["body"].as_str().unwrap().to_string();
            }
        } else {
            panic!("no mode {mode}");
        }
    }
}
