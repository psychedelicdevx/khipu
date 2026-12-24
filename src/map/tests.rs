use std::collections::HashMap;
use std::rc::Rc;

use super::{Map, Table};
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
