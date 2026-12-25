use super::*;

struct Brackets;

impl Helper for Brackets {
    fn open(&self, text: &str) -> usize {
        let count = |c| text.matches(c).count();
        count('{').saturating_sub(count('}'))
    }

    fn complete(&self, before: &str) -> (usize, Vec<String>) {
        let names = ["length", "let", "len", "über"];
        let word = before.rsplit(' ').next().unwrap_or_default();
        let found = names.iter().filter(|name| name.starts_with(word));
        (
            word.chars().count(),
            found.map(ToString::to_string).collect(),
        )
    }
}

fn typed(editor: &mut Editor, keys: &str) -> (Read, String) {
    let mut out = Vec::new();
    let mut edit = Edit::new(editor, ["> ", "... "], &Brackets, || (20, 6));
    let read = edit.run(&mut keys.as_bytes(), &mut out).unwrap();
    (read, String::from_utf8(out).unwrap())
}

fn line(keys: &str) -> String {
    match typed(&mut Editor::default(), keys).0 {
        Read::Line(text) => text,
        other => panic!("{other:?}"),
    }
}

const UP: &str = "\x1b[A";
const DOWN: &str = "\x1b[B";

#[test]
fn keys_move_and_change_the_line() {
    for (keys, expected) in [
        ("ac\x1b[Db\r", "abc"),
        ("bc\x01a\x05d\r", "abcd"),
        ("é世x\x7f!\r", "é世!"),
        ("one two\x1b[1;5D\x1b[1;5D1 \r", "1 one two"),
        ("one two\x17three\r", "one three"),
        ("one two\x1bb\x0b\x01\x19\r", "twoone "),
        ("one two\x15x\x19\r", "xone two"),
        ("abc\x01\x1b[3~\x04\r", "c"),
        ("one two\x01\x1bd\r", " two"),
        ("a\x1b[99;99Zb\x1bzc\r", "abc"),
    ] {
        assert_eq!(line(keys), expected, "{keys:?}");
    }
}

#[test]
fn an_open_bracket_goes_on_with_an_indented_line() {
    assert_eq!(line("if x {\ry\r}\r"), "if x {\n    y\n}");
    assert_eq!(line("a\x1b\rb\r"), "a\nb");
    let up = format!("if x {{\ry\r}}{UP}{UP}\x05 // z\r\x7f\x7f\x7f\x7f\x7f{DOWN}{DOWN}\r");
    assert_eq!(line(&up), "if x { // z\n    y\n}");
}

#[test]
fn a_paste_is_taken_as_it_is() {
    assert_eq!(
        line("\x1b[200~if x {\r\n\ty\r\n  }\x07\x1b[201~\r"),
        "if x {\n    y\n  }"
    );
}

#[test]
fn ctrl_c_gives_up_a_line_and_ctrl_d_ends_only_an_empty_one() {
    let mut editor = Editor::default();
    assert_eq!(typed(&mut editor, "abc\x03").0, Read::Stopped);
    assert_eq!(typed(&mut editor, "\x04").0, Read::Ended);
    assert_eq!(typed(&mut editor, "abc").0, Read::Ended);
    assert_eq!(typed(&mut editor, "\x1b[200~abc").0, Read::Ended);
}

fn with_history() -> Editor {
    let mut editor = Editor::default();
    for entry in [
        "let a = 1",
        "if a {\n    b\n}",
        "print(a)",
        "print(a)",
        "  secret",
    ] {
        editor.remember(entry);
    }
    editor
}

#[test]
fn up_and_down_go_through_the_history_and_back_to_the_draft() {
    let mut editor = with_history();
    let mut read = |keys: String| typed(&mut editor, &keys).0;
    let gives = |text: &str| Read::Line(text.to_string());
    assert_eq!(read(format!("{UP}\r")), gives("print(a)"));
    assert_eq!(
        read(format!("{UP}{UP}{UP}{UP}{UP}{UP}\r")),
        gives("let a = 1")
    );
    assert_eq!(read(format!("dra{UP}{DOWN}ft\r")), gives("draft"));
    assert_eq!(
        read(format!("{UP}{UP}{UP}c{DOWN}\r")),
        gives("if a {\n c   b\n}")
    );
}

#[test]
fn ctrl_r_searches_the_history() {
    let mut editor = with_history();
    let mut read = |keys: &str| typed(&mut editor, keys).0;
    let gives = |text: &str| Read::Line(text.to_string());
    assert_eq!(read("\x12a\r"), gives("print(a)"));
    assert_eq!(read("\x12a\x12\x12\r"), gives("let a = 1"));
    assert_eq!(read("\x12pri\x05!\r"), gives("print(a)!"));
    assert_eq!(read("new\x12pri\x03\r"), gives("new"));
    assert_eq!(read("\x12let zzz\r"), gives("let a = 1"));
    assert!(
        typed(&mut editor, "\x12let\x03\x03")
            .1
            .contains("search 'let': let a")
    );
}

#[test]
fn the_history_is_kept_in_a_file_only_its_owner_reads() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("khipu-line-{}", std::process::id()));
    let file = dir.join("deep").join("history");
    let mut editor = Editor::new(Some(file.clone()));
    editor.remember("one {\n}");
    Editor::new(Some(file.clone())).remember("two");
    assert_eq!(Editor::new(Some(file.clone())).entries, ["one {\n}", "two"]);
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let many: String = (0..2 * KEPT + 1).map(|n| stored(&n.to_string())).collect();
    std::fs::write(&file, format!("not json\n{many}")).unwrap();
    assert_eq!(Editor::new(Some(file.clone())).entries.len(), KEPT);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap().lines().count(),
        KEPT
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn tab_completes_what_is_sure_and_lists_the_rest() {
    assert_eq!(line("x ü\t\r"), "x über");
    assert_eq!(line("x leng\t\r"), "x length");
    assert_eq!(line("\tx\r"), "    x");
    let (read, shown) = typed(&mut Editor::default(), "x l\t\t\r");
    assert_eq!(read, Read::Line("x le".to_string()));
    assert!(shown.contains("length  let\r\nlen\r\n"), "{shown:?}");
    assert_eq!(line("x zz\t\r"), "x zz");
}

fn plain(text: &str, at: usize, colours: &[u8]) -> (Vec<String>, (usize, usize)) {
    let text: Vec<char> = text.chars().collect();
    laid_out(&text, at, ["> ", ".. "], colours, 8)
}

#[test]
fn long_and_wide_text_is_broken_where_the_window_ends() {
    let rows = |rows: &[&str]| rows.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(plain("abc", 1, &[]), (rows(&["> abc"]), (0, 3)));
    assert_eq!(plain("abcdef", 6, &[]), (rows(&["> abcdef", ""]), (1, 0)));
    assert_eq!(plain("abcdefg", 6, &[]), (rows(&["> abcdef", "g"]), (1, 0)));
    assert_eq!(
        plain("abcd\ne", 6, &[]),
        (rows(&["> abcd", ".. e"]), (1, 4))
    );
    assert_eq!(plain("abcde世", 6, &[]), (rows(&["> abcde", "世"]), (1, 2)));
    assert_eq!(
        plain("ab\nc", 0, &[31, 31, 31, 32]).0,
        rows(&["> \x1b[31mab\x1b[0m", ".. \x1b[32mc\x1b[0m"])
    );
}

#[test]
fn an_entry_taller_than_the_window_shows_the_part_with_the_cursor() {
    let tall = format!("{{{}{UP}{UP}{UP}{UP}{UP}{UP}{UP}{UP}\x03", "\r1".repeat(8));
    let (_, shown) = typed(&mut Editor::default(), &tall);
    let frames: Vec<&str> = shown.split("\x1b[J").collect();
    assert!(
        frames
            .iter()
            .all(|frame| frame.matches("\r\n").count() <= 6)
    );
}
