use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::{Id, Meaning, Plan, Project, extract, find, rename};
use crate::names::declares;
use crate::parser::Role;

fn project(files: &[(&str, &str)]) -> Project {
    let drafts: HashMap<PathBuf, String> = files
        .iter()
        .map(|(name, text)| (Path::new("/khipu-edit").join(name), (*text).to_string()))
        .collect();
    let mut project = Project::with(drafts);
    for (name, _) in files {
        project.open(&Path::new("/khipu-edit").join(name)).unwrap();
    }
    project
}

fn extracted(source: &str, first: usize, last: usize) -> Result<String, String> {
    let mut project = project(&[("main.kp", source)]);
    extract(&mut project, 0, first, last, "part").map(|plan| plan.changes[0].after.clone())
}

fn known(project: &mut Project, file: usize) -> Vec<Id> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for (index, meaning) in project.meanings(file).into_iter().enumerate() {
        let mention = &project.files[file].mentions[index];
        if let Meaning::Known(id) = meaning
            && (declares(&mention.role) || matches!(mention.role, Role::OwnMember(_)))
            && mention.role != Role::Result
            && !matches!(mention.name.as_str(), "self" | "_")
            && seen.insert(id.clone())
        {
            found.push(id);
        }
    }
    found
}

#[test]
fn every_name_in_the_examples_can_be_renamed_and_renamed_back() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut renamed = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "kp") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let ids = known(&mut project(&[("main.kp", &source)]), 0);
        for id in ids {
            let mut there = alone(&source);
            let old = id
                .member
                .clone()
                .unwrap_or_else(|| there.files[0].symbols[id.symbol].name.clone());
            let new = if old.starts_with(char::is_uppercase) {
                "Fresh_name"
            } else {
                "fresh_name"
            };
            let after = renamed_to(&mut there, &id, new)
                .unwrap_or_else(|error| panic!("{} {old}: {error}", path.display()));
            assert_ne!(after, source);
            let back = Id {
                member: id.member.as_ref().map(|_| new.to_string()),
                ..id.clone()
            };
            assert_eq!(
                renamed_to(&mut alone(&after), &back, &old).unwrap(),
                source,
                "{} {old}",
                path.display()
            );
            renamed += 1;
        }
    }
    assert!(renamed > 60, "{renamed}");
}

fn alone(source: &str) -> Project {
    let mut project = project(&[("main.kp", source)]);
    project.whole = true;
    project
}

fn renamed_to(project: &mut Project, id: &Id, new: &str) -> Result<String, String> {
    let plan: Plan = rename(project, id, new)?;
    assert!(plan.unsure.is_empty());
    Ok(plan.changes[0].after.clone())
}

#[test]
fn a_part_becomes_a_function_with_what_it_reads_and_leaves() {
    let source = "fn f(a: number, rows: list<number>) -> number {\n    let sum = a\n    for row in rows {\n        sum = sum + row\n    }\n    print(sum)\n    return sum\n}\n";
    assert_eq!(
        extracted(source, 3, 5).unwrap(),
        "fn part(rows: list<number>, sum: number) -> number {\n    for row in rows {\n        sum = sum + row\n    }\n    return sum\n}\n\nfn f(a: number, rows: list<number>) -> number {\n    let sum = a\n    sum = part(rows, sum)\n    print(sum)\n    return sum\n}\n"
    );
    assert!(
        extracted(source, 6, 7)
            .unwrap()
            .contains("    return part(sum)\n}\n")
    );
    assert!(
        extracted(source, 3, 4)
            .unwrap_err()
            .contains("not whole statements")
    );
    let last = "let a = 1\nprint(a)";
    assert_eq!(
        extracted(last, 2, 2).unwrap(),
        "let a = 1\nfn part() {\n    print(a)\n}\n\npart()"
    );
}

#[test]
fn an_update_reads_and_sets_its_name() {
    let source = "fn f(a: number) -> number {\n    let sum = 0\n    sum = a\n    sum += a\n    return 1\n}\n";
    assert_eq!(
        extracted(source, 3, 3).unwrap(),
        "fn part(sum: number, a: number) -> number {\n    sum = a\n    return sum\n}\n\nfn f(a: number) -> number {\n    let sum = 0\n    sum = part(sum, a)\n    sum += a\n    return 1\n}\n"
    );
    let mut there = alone(source);
    let id = known(&mut there, 0)
        .into_iter()
        .find(|id| there.files[0].symbols[id.symbol].name == "sum")
        .unwrap();
    assert_eq!(
        renamed_to(&mut there, &id, "all").unwrap(),
        source.replace("sum", "all")
    );
}

#[test]
fn a_part_keeps_its_text_over_several_lines_and_goes_above_a_block_comment() {
    let source = "/* what f\n   does */\n// and more\nfn f(n: number) {\n    if n > 0 {\n        print(\"\"\"\n  a ${n}\n    \n\"\"\")\n    }\n}\n";
    assert_eq!(
        extracted(source, 6, 9).unwrap(),
        "fn part(n: number) {\n    print(\"\"\"\n  a ${n}\n    \n\"\"\")\n}\n\n/* what f\n   does */\n// and more\nfn f(n: number) {\n    if n > 0 {\n        part(n)\n    }\n}\n"
    );
}

#[test]
fn a_part_says_what_it_uses_when_the_file_does() {
    let source = "fn f(path: string) -> string\n    uses File\n{\n    let text = File.read(path)\n    return text.trim()\n}\n";
    let after = extracted(source, 4, 4).unwrap();
    assert!(
        after.starts_with("fn part(path: string) -> string\n    uses File\n{\n"),
        "{after}"
    );
}

#[test]
fn a_part_is_refused_when_its_meaning_would_change() {
    for (source, first, last, why) in [
        (
            "fn f() {\n    let n = 0\n    let up = fn() { n = n + 1 }\n    up()\n    print(n)\n}\n",
            4,
            5,
            "'n' is shared with a function",
        ),
        (
            "let n = 1\nprint(n)\nfn show() {\n    print(n)\n}\n",
            1,
            2,
            "'n' is shared with a function",
        ),
        (
            "fn f() {\n    let a = 1\n    let b = 2\n    print(a, b)\n}\n",
            2,
            3,
            "more than one value for what follows: a, b",
        ),
        (
            "fn f(x: number) -> number {\n    if x > 1 {\n        return 1\n    }\n    return x\n}\n",
            2,
            4,
            "do not always",
        ),
        (
            "while true {\n    print(1)\n    break\n}\n",
            2,
            3,
            "belongs to a loop",
        ),
    ] {
        let error = extracted(source, first, last).unwrap_err();
        assert!(error.contains(why), "{source}\n{error}");
    }
}

#[test]
fn a_field_of_an_imported_struct_is_renamed_where_it_is_read() {
    let mut project = project(&[
        ("shapes.kp", "struct Square {\n    side: number,\n}\n"),
        (
            "main.kp",
            "import { Square } from \"shapes.kp\"\n\nfn width(s: Square) -> number {\n    return s.side\n}\n",
        ),
        (
            "deep.kp",
            "import { Box } from \"box.kp\"\n\nfn width(b: Box) -> number {\n    return b.inner.side\n}\n",
        ),
        (
            "box.kp",
            "import { Square } from \"shapes.kp\"\n\nstruct Box {\n    inner: Square,\n}\n",
        ),
    ]);
    project.whole = true;
    let id = Id {
        file: 0,
        symbol: 0,
        member: Some("side".to_string()),
    };
    let plan = rename(&mut project, &id, "edge").unwrap();
    assert!(plan.unsure.is_empty());
    let after: Vec<bool> = plan
        .changes
        .iter()
        .map(|change| change.after.contains("edge") && !change.after.contains("side"))
        .collect();
    assert_eq!(after, [true, true, true]);
}

#[test]
fn a_name_bound_by_a_pattern_is_renamed_without_its_field() {
    let source = "struct Point {
    x: number
    y: number
}
enum Shape {
    Circle(number)
    Rect(number, number)
}
let { x, y: down } = Point { x: 1, y: 2 }
fn f(s: Shape) -> number {
    return match s { Circle(r) | Rect(r, _) if r > x => r, _ => x }
}
let rows = [[[x].first()]]
for [n, ..] in rows { if let k = n { print(k, down) } }
";
    let folder = std::env::temp_dir().join(format!("khipu-edit-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("main.kp");
    std::fs::write(&path, source).unwrap();
    for (wanted, new, from, to) in [
        ("11:x", "left", "{ x, y: down }", "{ x: left, y: down }"),
        ("Point.x", "left", "{ x, y: down }", "{ left: x, y: down }"),
        (
            "11:r",
            "size",
            "Circle(r) | Rect(r, _) if r > x => r,",
            "Circle(size) | Rect(size, _) if size > x => size,",
        ),
        (
            "14:n",
            "item",
            "[n, ..] in rows { if let k = n",
            "[item, ..] in rows { if let k = item",
        ),
        (
            "14:k",
            "found",
            "let k = n { print(k,",
            "let found = n { print(found,",
        ),
    ] {
        let mut there = Project::with(HashMap::new());
        there.open(&path).unwrap();
        let id = find(&mut there, &format!("{}:{wanted}", path.display())).unwrap();
        let after = rename(&mut there, &id, new).unwrap().changes[0]
            .after
            .clone();
        assert!(after.contains(to) && !after.contains(from), "{after}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}
