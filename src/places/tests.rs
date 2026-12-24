use std::rc::Rc;

use super::{STEP, TEXTS, bytes_of, char_at, count, forget};
use crate::testing::string;
use crate::value::{append_text, charged};

fn agrees(text: &Rc<String>, at: usize) {
    let byte = |at| text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    for end in [at, at.saturating_add(1), at.saturating_add(STEP + 5)] {
        let found = bytes_of(text, at, end);
        assert_eq!(found, (byte(at), byte(end)), "{at} in {}", text.len());
    }
    assert_eq!(char_at(text, at), text.chars().nth(at));
}

#[test]
fn every_place_in_a_text_is_found_in_any_order() {
    for piece in ["a", "é", "aé日🦙", "🦙"] {
        for size in [0, 1, STEP - 1, STEP, STEP + 1, 3 * STEP, 5 * STEP + 7] {
            let letters: String = piece.chars().cycle().take(size).collect();
            for counted in [false, true] {
                let text = Rc::new(letters.clone());
                if counted {
                    assert_eq!(count(&text), size);
                }
                for step in 0..size + 3 {
                    agrees(&text, step * 37 % (size + 3));
                }
                agrees(&text, usize::MAX);
                assert_eq!(count(&text), size);
            }
        }
    }
}

#[test]
fn what_is_known_of_a_text_does_not_outlive_it() {
    for round in 0..1000 {
        let piece = ["a", "é", "日", "🦙"][round % 4];
        let text = Rc::new(piece.repeat(12 * STEP / piece.len()));
        assert_eq!(count(&text), 12 * STEP / piece.len());
        agrees(&text, 2 * STEP + round % STEP);
    }
}

#[test]
fn a_text_that_grows_takes_what_is_known_along() {
    let mut text = Rc::new("é".repeat(2 * STEP));
    let mut size = 2 * STEP;
    for round in 0..200 {
        assert_eq!(count(&text), size);
        agrees(&text, size - 1);
        let old = (round % 5 == 0).then(|| Rc::clone(&text));
        append_text(&mut text, "a🦙");
        if let Some(old) = old {
            assert_eq!(count(&old), size);
            agrees(&old, size - 1);
        }
        size += 2;
        agrees(&text, size - 1);
        agrees(&text, size);
    }
    let before = charged();
    append_text(&mut text, "b");
    count(&text);
    assert_eq!(charged() - before, 1);
}

#[test]
fn a_few_texts_are_read_side_by_side_without_starting_over() {
    forget();
    let texts: Vec<Rc<String>> = (0..TEXTS).map(|_| Rc::new("é".repeat(5000))).collect();
    let before = charged();
    for at in 0..5000 {
        for text in &texts {
            assert_eq!(count(text), 5000);
            assert_eq!(bytes_of(text, at, at), (2 * at, 2 * at));
        }
    }
    let (counted, first, kept) = (10_000, 2 * STEP, 10_000);
    assert!(charged() - before <= ((counted + first + kept) * TEXTS) as u64);
}

#[test]
fn more_texts_than_are_known_cost_one_walk_for_each_question() {
    forget();
    let texts: Vec<Rc<String>> = (0..=TEXTS).map(|_| Rc::new("é".repeat(5000))).collect();
    let before = charged();
    for _ in 0..10 {
        for text in &texts {
            assert_eq!(bytes_of(text, 4000, 4001), (8000, 8002));
        }
    }
    assert_eq!(charged() - before, 8002 * 10 * texts.len() as u64);
}

#[test]
fn a_dead_text_that_was_measured_still_lends_its_buffer() {
    let source = r#"let kept = []
let wide = "é".repeat(100)
for i in range(6) {
    let line = "${i}${wide}"
    let dead = "${len(line)}${wide}🦙"
    if len(dead) != 104 || dead[103] != "🦙" || line[100] != "é" {
        kept.push("wrong")
    }
    if i % 2 == 0 {
        kept.push(line)
    }
}
kept.map(fn(line) { return "${line[0]}${len(line)}" }).join(" ")"#;
    assert_eq!(string(source), "0101 2101 4101");
}

#[test]
fn tasks_that_take_turns_read_their_own_texts() {
    let source = r#"fn read(text: string, out: channel) {
    let seen = ""
    let i = 0
    while i < len(text) {
        seen = seen + text[i]
        i = i + 1
    }
    send(out, seen == text)
}
let out = channel()
for piece in ["a", "é", "日", "🦙", "aé", "日a", "é🦙", "xyz"] {
    for i in range(4) {
        spawn(read, "${i}${piece}".repeat(1000), out)
    }
}
let right = 0
for _ in range(32) {
    if receive(out) {
        right = right + 1
    }
}
"${right}""#;
    assert_eq!(string(source), "32");
}

#[test]
fn a_text_read_by_index_is_read_right_after_it_grew_in_place() {
    let source = r#"let wrong: list<string> = []
fn check(text: string, step: string) {
    let i = 0
    let shown = ""
    for c in text {
        if text[i] != c || text[len(text) - 1 - i] != text.slice(len(text) - 1 - i, len(text) - i) {
            wrong.push("${step} at ${i}")
        }
        shown = "${shown}${text[i]}"
        i = i + 1
    }
    if shown != text || i != len(text) {
        wrong.push("${step} length ${len(text)}")
    }
}
fn made(piece: string) -> string {
    let text = piece.repeat(50)
    check(text, "made")
    return text
}
fn grows(piece: string) {
    let text = piece.repeat(40)
    for turn in range(4) {
        check(text, "before")
        text = text + piece
        check(text, "one part")
        text = text + "🦙" + piece
        check(text, "two parts")
        text = text + "a" + piece + "${turn}é"
        check(text, "three parts")
        let same = text.trim().replace("nowhere", "").slice(0, 100000)
        let shared = Html.escape(text.trim())
        text = text + "日" + piece
        check(shared, "shared")
        check(same, "same")
        check(text, "after sharing")
        let joined = made(piece) + "ß" + piece
        check(joined, "a result that grew")
    }
}
let text = ""
for piece in ["a", "é", "日本", "a🦙", "xéy日z🦙"] {
    grows(piece)
    text = piece.repeat(40)
    for turn in range(4) {
        check(text, "global before")
        text = text + piece + "é"
        check(text, "global after")
        let other = text
        text = text + "🦙" + "b"
        check(other, "global shared")
        check(text, "global after sharing")
    }
}
wrong.join(", ")"#;
    assert_eq!(string(source), "");
}
