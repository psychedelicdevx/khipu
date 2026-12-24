use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;

use super::native::fits;
use crate::testing::{error, number, run, string};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("khipu-files-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn here(&self, source: &str) -> String {
        format!("let at = \"{}\"\n{source}", self.0.display())
    }

    fn does(&self, source: &str) {
        run(&self.here(source)).unwrap();
    }

    fn says(&self, source: &str) -> String {
        string(&self.here(source)).replace(&self.0.display().to_string(), "AT")
    }

    fn fails(&self, source: &str) -> String {
        let error = error(&self.here(source));
        assert_eq!(error.line, 2, "{}", error.message);
        assert!(crate::codes::code(&error.message, "runtime").is_some());
        error.message.replace(&self.0.display().to_string(), "AT")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn folders_are_made_with_their_parents_and_deleted_with_care() {
    let folder = Folder::new("folders");
    folder.does("File.make_folder(at + \"/a/b/c\")\nFile.make_folder(at + \"/a/b/c\")");
    folder.does("File.write(at + \"/a/b/one\", \"1\")");
    assert_eq!(
        folder.fails("File.make_folder(at + \"/a/b/one\")"),
        "cannot make the folder AT/a/b/one: there is a file of that name"
    );
    assert_eq!(
        folder.fails("File.delete_folder(at + \"/a\")"),
        "cannot delete the folder AT/a: it is not empty, File.delete_folder_and_contents deletes what is in it too"
    );
    assert_eq!(
        folder.fails("File.delete_folder(at + \"/a/b/one\")"),
        "cannot delete the folder AT/a/b/one: it is not a folder, use File.delete"
    );
    assert_eq!(
        folder.fails("File.delete_folder(at + \"/none\")"),
        "cannot delete the folder AT/none: it does not exist"
    );
    folder.does("File.delete_folder(at + \"/a/b/c\")");
    symlink(folder.0.join("a"), folder.0.join("link")).unwrap();
    for name in ["link", "link/"] {
        assert_eq!(
            folder.fails(&format!(
                "File.delete_folder_and_contents(at + \"/{name}\")"
            )),
            format!("cannot delete the folder AT/{name}: it is not a folder, use File.delete")
        );
    }
    folder.does("File.delete_folder_and_contents(at + \"/a\")");
    assert!(!folder.0.join("a").exists());
}

#[test]
fn a_copy_holds_the_same_and_nothing_is_copied_onto_itself() {
    let folder = Folder::new("copy");
    folder.does("File.write(at + \"/one\", \"1\")\nFile.copy(at + \"/one\", at + \"/two\")");
    assert_eq!(folder.says("File.read(at + \"/two\")"), "1");
    fs::hard_link(folder.0.join("one"), folder.0.join("same")).unwrap();
    for name in ["one", "same", "./one"] {
        assert_eq!(
            folder.fails(&format!("File.copy(at + \"/one\", at + \"/{name}\")")),
            format!("cannot copy AT/one to AT/{name}: they are the same file")
        );
    }
    assert_eq!(folder.says("File.read(at + \"/one\")"), "1");
    for (call, message) in [
        (
            "copy(at + \"/no\", at + \"/x\")",
            "cannot copy AT/no: it does not exist",
        ),
        (
            "copy(at + \"/one\", at + \"/no/x\")",
            "cannot copy AT/one to AT/no/x: the folder to copy to does not exist",
        ),
        (
            "copy(at, at + \"/x\")",
            "cannot copy AT to AT/x: it is a folder, use File.copy_folder",
        ),
        (
            "copy_folder(at + \"/one\", at + \"/x\")",
            "cannot copy AT/one to AT/x: it is a file, use File.copy",
        ),
        (
            "copy_folder(at, at + \"/x/y\")",
            "cannot copy AT to AT/x/y: that is inside it",
        ),
        (
            "copy_folder(at + \"/no\", at + \"/x\")",
            "cannot copy AT/no: it does not exist",
        ),
    ] {
        assert_eq!(folder.fails(&format!("File.{call}")), message);
    }
}

#[test]
fn a_folder_is_copied_with_its_links_and_permissions() {
    let folder = Folder::new("tree");
    let at = |name: &str| folder.0.join(name);
    fs::create_dir_all(at("a/deep/er")).unwrap();
    fs::write(at("a/deep/er/one"), "1").unwrap();
    fs::write(at("outside"), "kept").unwrap();
    symlink("deep/er/one", at("a/link")).unwrap();
    fs::set_permissions(at("a/deep/er/one"), fs::Permissions::from_mode(0o640)).unwrap();
    fs::set_permissions(at("a/deep"), fs::Permissions::from_mode(0o555)).unwrap();
    fs::create_dir_all(at("b/deep/er")).unwrap();
    symlink(at("outside"), at("b/deep/er/one")).unwrap();
    folder.does("File.copy_folder(at + \"/a\", at + \"/b\")");
    assert_eq!(fs::read_to_string(at("b/link")).unwrap(), "1");
    assert_eq!(
        fs::read_link(at("b/link")).unwrap().to_str(),
        Some("deep/er/one")
    );
    assert_eq!(fs::read_to_string(at("outside")).unwrap(), "kept");
    assert_eq!(at("b/deep").metadata().unwrap().mode() & 0o777, 0o555);
    assert_eq!(
        at("b/deep/er/one").metadata().unwrap().mode() & 0o777,
        0o640
    );
    for name in ["a/deep", "b/deep"] {
        fs::set_permissions(at(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn a_file_or_folder_moves_and_a_link_moves_as_a_link() {
    let folder = Folder::new("move");
    folder.does("File.make_folder(at + \"/a\")\nFile.write(at + \"/a/one\", \"1\")");
    symlink("a/one", folder.0.join("link")).unwrap();
    folder.does("File.move(at + \"/a\", at + \"/b\")\nFile.move(at + \"/link\", at + \"/b/link\")");
    assert_eq!(folder.says("File.read(at + \"/b/one\")"), "1");
    assert_eq!(
        folder.says("File.info(at + \"/b/link\").link ?? \"\""),
        "a/one"
    );
    assert_eq!(
        folder.fails("File.move(at + \"/no\", at + \"/x\")"),
        "cannot move AT/no: it does not exist"
    );
    assert_eq!(
        folder.fails("File.move(at + \"/b/one\", at + \"/no/x\")"),
        "cannot move AT/b/one to AT/no/x: the folder to move it to does not exist"
    );
}

#[test]
fn what_is_known_about_a_file() {
    let folder = Folder::new("info");
    folder
        .does("File.write(at + \"/one\", \"four\")\nFile.set_permissions(at + \"/one\", \"600\")");
    symlink("one", folder.0.join("link")).unwrap();
    symlink("nowhere", folder.0.join("dead")).unwrap();
    let info = |name: &str| {
        folder.says(&format!(
            "let i = File.info(at + \"/{name}\")\n\"${{i.size}} ${{i.kind}} ${{i.permissions}} ${{i.link}}\""
        ))
    };
    assert_eq!(info("one"), "4 file 600 none");
    assert_eq!(info("link"), "4 file 600 one");
    assert!(info("dead").starts_with("7 link "), "{}", info("dead"));
    assert!(info("").contains(" folder "));
    let age = number(&folder.here("Process.now() - File.info(at + \"/one\").changed"));
    assert!((-2.0..60.0).contains(&age), "{age}");
    assert_eq!(
        folder.fails("File.info(at + \"/no\")"),
        "cannot look at AT/no: it does not exist"
    );
    for wrong in ["64", "00644", "648", "rw-", "+44"] {
        assert_eq!(
            folder.fails(&format!("File.set_permissions(at + \"/one\", \"{wrong}\")")),
            format!(
                "'permissions' should be three or four digits from 0 to 7, such as \"644\", got \"{wrong}\""
            )
        );
    }
}

#[test]
fn a_pattern_fits_a_name() {
    for (pattern, name, does) in [
        ("*", "", true),
        ("*", ".hidden", true),
        ("*.kp", "main.kp", true),
        ("*.kp", "main.kpx", false),
        ("a*b*c", "axxbxxbc", true),
        ("a*b*c", "axxbxxb", false),
        ("?", "ü", true),
        ("?", "", false),
        ("m?in*", "main", true),
        ("a", "ab", false),
    ] {
        assert_eq!(fits(pattern, name), does, "{pattern} {name}");
    }
    assert!(!fits(&"*a".repeat(50), &"a".repeat(49)));
    assert!(!fits(&"*a".repeat(200), &format!("{}b", "a".repeat(5000))));
}

#[test]
fn a_tree_is_walked_and_searched_without_following_links() {
    let folder = Folder::new("walk");
    for name in ["src/db", "src/web/old", "docs"] {
        fs::create_dir_all(folder.0.join(name)).unwrap();
    }
    for name in [
        "src/a.kp",
        "src/db/a.kp",
        "src/db/b.md",
        "src/web/old/a.kp",
        "docs/a.md",
    ] {
        fs::write(folder.0.join(name), "").unwrap();
    }
    symlink("..", folder.0.join("src/up")).unwrap();
    let list = |call: &str| {
        folder
            .says(&format!("{call}.join(\" \")"))
            .replace("AT/", "")
    };
    assert_eq!(
        list("File.walk(at + \"/src\")"),
        "src/a.kp src/db src/db/a.kp src/db/b.md src/up src/web src/web/old src/web/old/a.kp"
    );
    for (pattern, found) in [
        ("*", "docs src"),
        ("**/*.md", "docs/a.md src/db/b.md"),
        ("src/*.kp", "src/a.kp"),
        ("src/**/a.kp", "src/a.kp src/db/a.kp src/web/old/a.kp"),
        ("**/old/**", "src/web/old/a.kp"),
        ("**/**/old", "src/web/old"),
        ("src/up/docs/*", "src/up/docs/a.md"),
        ("s?c/d*", "src/db"),
        ("docs/a.md", "docs/a.md"),
        ("docs/no.md", ""),
        ("docs/a.md/*", ""),
        ("no/**", ""),
    ] {
        assert_eq!(
            list(&format!("File.find(at + \"/{pattern}\")")),
            found,
            "{pattern}"
        );
    }
    assert_eq!(
        folder.fails("File.walk(at + \"/no\")"),
        "cannot list AT/no: it does not exist"
    );
}

#[test]
fn a_file_is_replaced_in_one_step_and_keeps_its_permissions_and_links() {
    let folder = Folder::new("replace");
    folder.does(
        "File.replace(at + \"/one\", \"1\")\nFile.set_permissions(at + \"/one\", \"600\")\nFile.replace_bytes(at + \"/one\", bytes([50]))",
    );
    symlink("one", folder.0.join("link")).unwrap();
    folder.does("File.replace(at + \"/link\", File.read(at + \"/one\") + \"3\")");
    assert_eq!(folder.says("File.read(at + \"/one\")"), "23");
    assert_eq!(folder.says("File.info(at + \"/one\").permissions"), "600");
    assert_eq!(folder.says("File.info(at + \"/link\").link ?? \"\""), "one");
    assert_eq!(folder.says("File.list(at).join(\" \")"), "link one");
    assert_eq!(
        folder.fails("File.replace(at, \"\")"),
        "cannot write AT: it is a folder"
    );
    assert_eq!(
        folder.fails("File.replace(at + \"/no/one\", \"\")"),
        "cannot write AT/no/one: it does not exist"
    );
}

#[test]
fn a_piece_of_a_file_is_read() {
    let folder = Folder::new("piece");
    folder.does("File.write(at + \"/one\", \"abcdef\")");
    let piece = |start: &str, length: &str| {
        folder.says(&format!(
            "File.read_piece(at + \"/one\", {start}, {length}).to_string() ?? \"\""
        ))
    };
    assert_eq!(piece("1", "3"), "bcd");
    assert_eq!(piece("4", "1000000000000"), "ef");
    assert_eq!(piece("9", "3"), "");
    assert_eq!(
        folder.fails("File.read_piece(at + \"/one\", -1, 3)"),
        "'start' should be 0 or more, got -1"
    );
    assert_eq!(
        folder.fails("File.read_piece(at + \"/one\", 0, 0.5)"),
        "File.read_piece needs a whole number, got 0.5"
    );
}

#[test]
fn a_file_that_grows_is_followed_through_being_cut_and_replaced() {
    let folder = Folder::new("follow");
    let got = folder.says(
        "let log = at + \"/log\"\nFile.write(log, \"old\\none\\ntw\")\nlet lines = File.follow(log, 4)\nlet got = [receive(lines)]\nFile.append(log, \"o\\n\")\npush(got, receive(lines))\nFile.write(log, \"3\\n\")\npush(got, receive(lines))\nFile.replace(log, \"four\\nfive\\n\")\npush(got, receive(lines))\npush(got, receive(lines))\nclose(lines)\npush(got, \"${receive(lines)}\")\ngot.join(\" \")",
    );
    assert_eq!(got, "one two 3 four five none");
    assert_eq!(
        folder.fails("File.follow(at, 0)"),
        "cannot follow AT: it is not a file"
    );
    assert_eq!(
        folder.fails("send(File.follow(at + \"/log\", 0), 1)"),
        "a file that is followed cannot be sent values"
    );
}

#[test]
fn a_task_hears_what_changes_in_a_folder() {
    let folder = Folder::new("watch");
    let got = folder.says(
        "let changes = File.watch(at)\nFile.write(at + \"/one\", \"1\")\nlet first = receive(changes)\nFile.delete(at + \"/one\")\nlet second = receive(changes)\nclose(changes)\n\"${first.kind} ${first.path} ${second.kind} ${second.path}\"",
    );
    assert_eq!(got, "created AT/one deleted AT/one");
    assert_eq!(
        folder.fails("File.watch(at + \"/no\")"),
        "cannot watch AT/no: it does not exist"
    );
}
