use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;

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
