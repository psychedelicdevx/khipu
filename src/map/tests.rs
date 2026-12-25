use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher};
use std::rc::Rc;

use super::{EMPTY, Map, Table, feed, home};
use crate::checker::Checker;
use crate::gc;
use crate::parser::Parser;
use crate::testing::{error, run};
use crate::value::{EnumDef, EnumValue, Value};

fn text(text: &str) -> Value {
    Value::str(text)
}

fn keys(map: &Map) -> Vec<String> {
    map.keys().map(Value::to_string).collect()
}

#[test]
fn keeps_the_order_keys_were_added_in() {
    let mut map = Map::default();
    for key in ["pear", "apple", "fig"] {
        map.insert(text(key), Value::None).unwrap();
    }
    map.insert(text("apple"), Value::Number(2.0)).unwrap();
    assert_eq!(keys(&map), ["pear", "apple", "fig"]);
    map.remove(&text("pear")).unwrap();
    map.insert(text("pear"), Value::None).unwrap();
    assert_eq!(keys(&map), ["apple", "fig", "pear"]);
}

#[test]
fn agrees_with_a_known_map_over_many_random_steps() {
    let mut map: Table<u64> = Table::default();
    let mut known: HashMap<u64, u64> = HashMap::new();
    let mut order: Vec<u64> = Vec::new();
    let mut seed = 7u64;
    for step in 0..60_000u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let spread = if step % 20_000 < 10_000 { 3000 } else { 40 };
        let key = (seed >> 20) % spread;
        let value = Value::Number(key as f64);
        if seed % 5 < 3 {
            assert_eq!(map.insert(value, step).unwrap(), known.insert(key, step));
            if !order.contains(&key) {
                order.push(key);
            }
        } else {
            assert_eq!(map.remove(&value).unwrap(), known.remove(&key));
            order.retain(|other| *other != key);
        }
        assert_eq!(map.len(), known.len());
        assert!(map.entries.len() <= 2 * map.len() + 9);
    }
    let found: Vec<f64> = map
        .keys()
        .map(|key| match key {
            Value::Number(n) => *n,
            other => panic!("{other} was never added"),
        })
        .collect();
    let order: Vec<f64> = order.into_iter().map(|key| key as f64).collect();
    assert_eq!(found, order);
    for (key, value) in &known {
        assert_eq!(map.get(&Value::Number(*key as f64)), Ok(Some(value)));
    }
}

#[test]
fn keys_chosen_to_share_a_slot_are_spread_by_the_secret() {
    let slots = 1024;
    let chosen: Vec<Value> = (0..)
        .map(|n| text(&format!("key{n}")))
        .filter(|key| {
            let mut state = DefaultHasher::new();
            feed(key, &mut state).unwrap();
            home(state.finish()).is_multiple_of(slots)
        })
        .take(300)
        .collect();
    let mut map = Map::default();
    for key in &chosen {
        map.insert(key.clone(), Value::None).unwrap();
    }
    assert!(map.slots.len() <= slots);
    let mask = map.slots.len() - 1;
    let steps: usize = (0..map.slots.len())
        .filter(|at| map.slots[*at] != EMPTY)
        .map(|at| at.wrapping_sub(home(map.slots[at])) & mask)
        .sum();
    assert!(
        steps < 10 * chosen.len(),
        "{steps} steps, 44850 without a secret"
    );
}

#[test]
fn both_zeros_are_one_key_and_nan_is_none() {
    let mut map = Map::default();
    map.insert(Value::Number(-0.0), Value::Bool(true)).unwrap();
    assert!(map.has(&Value::Number(0.0)).unwrap());
    assert_eq!(keys(&map), ["0"]);
    assert_eq!(
        map.has(&Value::Number(f64::NAN)).unwrap_err(),
        "NaN cannot be a key, since it is not equal to itself"
    );
}

#[test]
fn a_key_of_another_type_is_another_key() {
    let mut map = Map::default();
    map.insert(text("1"), Value::None).unwrap();
    map.insert(Value::Number(1.0), Value::None).unwrap();
    map.insert(Value::Bool(true), Value::None).unwrap();
    assert_eq!(map.len(), 3);
    assert_eq!(
        map.has(&Value::list(Vec::new())).unwrap_err(),
        "a key must be a number, a string, a bool or an enum variant, got list"
    );
}

#[test]
fn a_variant_is_found_by_what_it_holds() {
    let def = Rc::new(EnumDef {
        name: Rc::from("Cell"),
        variants: vec![(Rc::from("At"), 2), (Rc::from("Off"), 0)],
    });
    let at = |x: Value, y: f64| {
        Value::enumeration(EnumValue {
            def: Rc::clone(&def),
            variant: 0,
            values: vec![x, Value::Number(y)],
        })
    };
    let mut map = Map::default();
    let one = || Value::Number(1.0);
    map.insert(at(one(), 2.0), text("here")).unwrap();
    assert!(map.has(&at(one(), 2.0)).unwrap());
    assert!(!map.has(&at(one(), 3.0)).unwrap());
    assert!(!map.has(&at(Value::None, 2.0)).unwrap());
    assert_eq!(
        map.has(&at(Value::list(Vec::new()), 2.0)).unwrap_err(),
        "a key must be a number, a string, a bool or an enum variant, got list"
    );
}

fn shows(source: &str, wanted: &str) {
    match run(source).unwrap() {
        Some(found) => assert_eq!(found.to_string(), wanted, "{source}"),
        None => panic!("no value from {source}"),
    }
}

fn fails(source: &str, message: &str, line: usize) {
    let found = error(source);
    assert_eq!((found.message.as_str(), found.line), (message, line));
}

fn refused(source: &str, message: &str, line: usize) {
    let program = Parser::parse(source).unwrap();
    let found = Checker::new().check(&program).unwrap_err();
    assert_eq!((found.message.as_str(), found.line), (message, line));
}

#[test]
fn a_map_is_read_written_and_shown_in_its_order() {
    shows("[:]", "[:]");
    shows(
        "let m: map<string, number> = Map.new()\nm[\"b\"] = 1\nm[\"a\"] = 2\nm[\"b\"] = 3\nm",
        "[\"b\": 3, \"a\": 2]",
    );
    shows(
        "[1: \"one\", true: none, \"x\": [2]]",
        "[1: \"one\", true: none, \"x\": [2]]",
    );
    shows("[\"a\": 1,\n \"b\": 2,\n]", "[\"a\": 1, \"b\": 2]");
    shows(
        "let m = [\"a\": 1]\n[m[\"a\"], m.get(\"a\"), m.get(\"b\"), m.get_or(\"b\", 5)]",
        "[1, 1, none, 5]",
    );
    shows(
        "let m = [1: 1, 2: 2]\n[m.remove(1), m.remove(1), m.len(), len(m)]",
        "[1, none, 1, 1]",
    );
    shows("Map.from({ a: 1, b: 2 })", "[\"a\": 1, \"b\": 2]");
    shows(
        "let m = [\"a\": 1]\nm[\"me\"] = 2\nlet n = m.copy()\nn[\"a\"] = 9\nm",
        "[\"a\": 1, \"me\": 2]",
    );
}

#[test]
fn entries_of_a_literal_are_worked_out_from_left_to_right() {
    shows(
        "let seen = []\nfn note(x: any) -> any {\n    seen.push(x)\n    return x\n}\n[note(1): note(2), note(3): note(4)]\nseen",
        "[1, 2, 3, 4]",
    );
}

#[test]
fn maps_and_sets_are_equal_in_any_order() {
    shows(
        "[\"a\": [1], \"b\": [2]] == [\"b\": [2], \"a\": [1]]",
        "true",
    );
    shows("[\"a\": 1] == [\"a\": 2]", "false");
    shows("[\"a\": 1] == [\"b\": 1]", "false");
    shows("Set.from([1, 2]) == Set.from([2, 1, 1])", "true");
    shows("Set.from([1, 2]) == Set.from([1, 3])", "false");
}

#[test]
fn a_map_that_holds_itself_is_shown_and_freed() {
    shows("let m: map = Map.new()\nm[\"me\"] = m\nm", "[\"me\": ...]");
    gc::collect();
    let before = gc::tracked();
    run("let i = 0\nwhile i < 1000 {\n    let m: map = Map.new()\n    m[\"me\"] = m\n    i = i + 1\n}").unwrap();
    gc::collect();
    assert!(gc::tracked() < before + 400);
}

#[test]
fn a_loop_goes_over_the_keys_there_were_when_it_began() {
    shows(
        "let m = [\"a\": 1, \"b\": 2, \"c\": 3]\nlet seen = []\nfor key in m {\n    seen.push(key)\n    m.remove(key)\n    m[key + \"!\"] = 0\n}\n[seen, m.keys()]",
        "[[\"a\", \"b\", \"c\"], [\"a!\", \"b!\", \"c!\"]]",
    );
    shows(
        "let s = Set.from([1, 2])\nlet total = 0\nfor item in s {\n    s.add(item + 10)\n    total = total + item\n}\n[total, s.len()]",
        "[3, 4]",
    );
}

#[test]
fn sets_join_and_part() {
    let two = "let a = Set.from([1, 2, 3])\nlet b = Set.from([3, 4])\n";
    shows(&format!("{two}a.union(b)"), "Set.from([1, 2, 3, 4])");
    shows(&format!("{two}a.intersect(b)"), "Set.from([3])");
    shows(&format!("{two}a.minus(b)"), "Set.from([1, 2])");
    shows(
        &format!("{two}[a.is_subset(b), Set.from([4]).is_subset(b), a]"),
        "[false, true, Set.from([1, 2, 3])]",
    );
}

#[test]
fn a_copy_goes_to_a_task() {
    shows(
        "enum Cell {\n    At(number, number)\n    Off\n}\nlet m: map<Cell, any> = [Cell.At(1, 2): Set.from([\"x\"]), Cell.Off: [1: 2]]\nlet back = channel()\nspawn(fn() {\n    m[Cell.Off] = 0\n    send(back, m)\n})\nlet copy = receive(back)\n[copy[Cell.At(1, 2)].has(\"x\"), copy[Cell.Off], m[Cell.Off][1]]",
        "[true, 0, 2]",
    );
}

#[test]
fn what_is_missing_or_cannot_be_a_key_is_named() {
    fails(
        "let m = [\"a\": 1]\n\nm[\"b\"]",
        "the map has no key \"b\"",
        3,
    );
    let wrong = "a key must be a number, a string, a bool or an enum variant, got";
    fails("let m: map = [:]\nm[[1]] = 2", &format!("{wrong} list"), 2);
    fails(
        "let key: any = none\nlet m = [key: 1]",
        &format!("{wrong} none"),
        2,
    );
    fails(
        "let s: set = Set.new()\ns.add({ a: 1 })",
        &format!("{wrong} record"),
        2,
    );
    fails(
        "let s = Set.from([0 / 0])",
        "NaN cannot be a key, since it is not equal to itself",
        1,
    );
    fails(
        "Map.from([[\"a\", 1], [\"b\"]])",
        "Map.from needs pairs like [key, value], got a list of 1 at index 1",
        1,
    );
    fails(
        "Map.from([1])",
        "Map.from needs pairs like [key, value], got number at index 0",
        1,
    );
    fails(
        "Map.from(1)",
        "Map.from needs a list of pairs, a record or a map, got number",
        1,
    );
}

#[test]
fn a_key_too_deep_to_compare_is_an_error() {
    fails(
        "enum Chain {\n    End\n    Link(Chain)\n}\nlet chain = Chain.End\nfor i in range(300) {\n    chain = Chain.Link(chain)\n}\nSet.from([chain])",
        "cannot use values nested more than 200 levels deep as a key",
        9,
    );
}

#[test]
fn the_checker_knows_what_a_map_holds() {
    let wrong = "a key must be a number, a string, a bool or an enum variant, got";
    refused(
        "let m = [\"a\": 1]\nm[1]",
        "a key of this map must be string, got number",
        2,
    );
    refused(
        "let m = [\"a\": 1]\nm[1] = 2",
        "a key of this map must be string, got number",
        2,
    );
    refused(
        "let m = [\"a\": 1]\nm[\"b\"] = \"x\"",
        "cannot put string into map<string, number>",
        2,
    );
    refused(
        "let m = [\"a\": 1]\nlet n: string = m[\"a\"]",
        "'n' should be string, got number",
        2,
    );
    refused(
        "let m = [\"a\": 1]\nlet n: number = m.get(\"a\")",
        "'n' should be number, got number? (it might be none, use ?? to give a fallback)",
        2,
    );
    refused(
        "let m = [\"a\": 1]\nm.has(2)",
        "argument 1 of 'map.has' should be string, got number",
        2,
    );
    refused(
        "let m: map<list<number>, number> = Map.new()",
        &format!("{wrong} list<number>"),
        1,
    );
    refused(
        "struct P {\n    x: number\n}\nlet s = Set.from([P { x: 1 }])",
        &format!("{wrong} P"),
        4,
    );
    refused("let m = [[1]: 2]", &format!("{wrong} list<number>"), 1);
    refused(
        "for key in [\"a\": 1] {\n    let n: number = key\n}",
        "'n' should be number, got string",
        2,
    );
    refused(
        "let s = Set.from([1])\ns.add(\"x\")",
        "argument 1 of 'set.add' should be number, got string",
        2,
    );
    refused(
        "let s = Set.from([1])\ns[0]",
        "cannot index into set<number>",
        2,
    );
    refused(
        "let m = [\"a\": 1]\nm.size()",
        "map has no method 'size'",
        2,
    );
}

#[test]
fn a_literal_takes_the_type_that_is_asked_for() {
    let sound = |source: &str| {
        let program = Parser::parse(source).unwrap();
        Checker::new().check(&program).unwrap();
    };
    sound("let m: map<string, number?> = [\"a\": 1, \"b\": none]\nlet n: number? = m[\"a\"]");
    sound("let m: map<string, list<number>> = [\"a\": [], \"b\": [1]]\nm[\"c\"] = []");
    sound(
        "fn most<K>(m: map<K, number>) -> K? {\n    for key in m {\n        return key\n    }\n    return none\n}\nlet k: string? = most([\"a\": 1])",
    );
    sound("let m: map<string, map<number, set<string>>> = [:]\nm[\"a\"] = Map.new()");
}

#[test]
fn a_literal_says_what_is_wrong_with_it() {
    let wrong = |source: &str| {
        let found = Parser::parse(source).unwrap_err();
        (found.message, found.line)
    };
    assert_eq!(
        wrong("[\"a\": 1,\n \"a\": 2]"),
        ("key \"a\" is listed twice".to_string(), 2)
    );
    assert_eq!(
        wrong("[1: 1, 1.0: 2]"),
        ("key 1 is listed twice".to_string(), 1)
    );
    assert_eq!(wrong("[1: 1, 2]"), ("expected ':', got ']'".to_string(), 1));
    assert_eq!(
        wrong("[1, 2: 3]"),
        ("expected ',' or ']', got ':'".to_string(), 1)
    );
    assert_eq!(
        wrong("[1: 2"),
        ("expected ']', got end of input".to_string(), 1)
    );
}

#[test]
fn both_are_written_as_json() {
    shows(
        "Json.stringify({ m: [\"b\": 1, \"a\": [true]], s: Set.from([2, 1]) })",
        "{\"m\":{\"b\":1,\"a\":[true]},\"s\":[2,1]}",
    );
    shows("Map.from(Json.parse(\"{\\\"x\\\": 1}\")).get(\"x\")", "1");
    fails(
        "Json.stringify([1: 2])",
        "only a map with string keys can be written as JSON, got the key 1",
        1,
    );
}
