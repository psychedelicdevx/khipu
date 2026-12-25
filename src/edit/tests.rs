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

#[test]
fn a_parameter_takes_the_arguments_that_name_it_along() {
    let files = [
        (
            "lib.kp",
            "fn connect(host: string, port: number = 1) -> number {\n    return port\n}\nstruct Box {\n    port: number\n    fn grown(self, port: number) -> number {\n        return self.port + port\n    }\n}\n",
        ),
        (
            "main.kp",
            "import { connect, Box } from \"lib.kp\"\nimport lib from \"lib.kp\"\nlet port = 3\nconnect(\"a\", port: port)\nlib.connect(\"a\", port: 2)\nBox { port: 1 }.grown(port: 2)\n",
        ),
    ];
    let named = |project: &Project, line: usize| {
        let file = &project.files[0];
        let at = |symbol: &&crate::names::Symbol| {
            symbol.name == "port" && file.line_of(symbol.at) == line
        };
        Id {
            file: 0,
            symbol: file.symbols.iter().position(|symbol| at(&symbol)).unwrap(),
            member: None,
        }
    };
    let mut first = project(&files);
    first.whole = true;
    let id = named(&first, 1);
    let plan = rename(&mut first, &id, "door").unwrap();
    assert!(
        plan.changes[0]
            .after
            .contains("door: number = 1) -> number {\n    return door\n")
    );
    assert!(plan.changes[1].after.contains(
        "connect(\"a\", door: port)\nlib.connect(\"a\", door: 2)\nBox { port: 1 }.grown(port: 2)"
    ));
    let mut second = project(&files);
    second.whole = true;
    let id = named(&second, 6);
    let plan = rename(&mut second, &id, "by").unwrap();
    assert!(plan.changes[0].after.contains("return self.port + by"));
    assert!(plan.changes[1].after.contains("grown(by: 2)"));
}

#[test]
fn both_names_of_a_loop_and_the_name_of_a_type_are_renamed() {
    let source = "type Size = number\nfn f(xs: list<Size>) -> Size {\n    let sum: Size = 0\n    for at, x in xs {\n        sum = sum + at * x\n    }\n    return sum\n}\n";
    for (name, line, to, expected) in [
        (
            "Size",
            1,
            "Width",
            "type Width = number\nfn f(xs: list<Width>) -> Width {\n    let sum: Width = 0",
        ),
        (
            "at",
            4,
            "index",
            "for index, x in xs {\n        sum = sum + index * x",
        ),
        (
            "x",
            4,
            "item",
            "for at, item in xs {\n        sum = sum + at * item",
        ),
    ] {
        let mut project = alone(source);
        let file = &project.files[0];
        let symbol = file
            .symbols
            .iter()
            .position(|symbol| symbol.name == name && file.line_of(symbol.at) == line)
            .unwrap();
        let id = Id {
            file: 0,
            symbol,
            member: None,
        };
        let plan = rename(&mut project, &id, to).unwrap();
        assert!(
            plan.changes[0].after.contains(expected),
            "{}",
            plan.changes[0].after
        );
    }
}
