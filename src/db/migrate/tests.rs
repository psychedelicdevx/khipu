use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use crate::interpreter::Interpreter;
use crate::testing::run_in;

struct Project {
    folder: PathBuf,
    connect: String,
    interpreter: Interpreter,
}

impl Project {
    fn new(name: &str, connect: &str) -> Project {
        let folder =
            std::env::temp_dir().join(format!("khipu-migrate-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut project = Project {
            folder,
            connect: connect.to_string(),
            interpreter: Interpreter::new(),
        };
        project.run(&format!("let db = {connect}")).unwrap();
        project.clean().unwrap();
        project
    }

    fn clean(&mut self) -> Result<(), String> {
        for table in ["khipu_migrations", "migrated_users", "migrated_notes"] {
            self.run(&format!("db.execute(\"drop table if exists {table}\", [])"))?;
        }
        Ok(())
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.folder.join(name), text).unwrap();
    }

    fn run(&mut self, source: &str) -> Result<String, String> {
        let source = source.replace("FOLDER", &self.folder.to_string_lossy());
        run_in(&mut self.interpreter, &source)
            .map(|value| value.map_or(String::new(), |value| value.to_string()))
            .map_err(|error| error.message)
    }

    fn migrate(&mut self) -> Result<String, String> {
        self.run("Migrate.run(db, \"FOLDER\")")
    }

    fn states(&mut self) -> String {
        self.run(
            "Migrate.status(db, \"FOLDER\").map(fn(file: record) -> any { return file.state })",
        )
        .unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = self.clean();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

const USERS: &str = "create table migrated_users (id integer primary key, name varchar(80));\n-- two statements\ninsert into migrated_users values (1, 'ada; bo');\n-- the end";

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn databases(test: &str) -> Vec<(&'static str, String)> {
    let name = format!("khipu-migrate-{}-{test}.db", std::process::id());
    let file = std::env::temp_dir().join(name);
    let _ = std::fs::remove_file(&file);
    let mut all = vec![("sqlite", format!("Sqlite.connect(\"{}\")", file.display()))];
    for (kind, name, module) in [
        ("postgres", "KHIPU_POSTGRES_URL", "Postgres"),
        ("mysql", "KHIPU_MYSQL_URL", "Mysql"),
        ("mariadb", "KHIPU_MARIADB_URL", "Mysql"),
    ] {
        match std::env::var(name) {
            Ok(url) => {
                let own_pool = if url.contains('?') { "&" } else { "?" };
                all.push((kind, format!("{module}.connect(\"{url}{own_pool}\")")));
            }
            Err(_) => println!("skipped {kind}: set {name} to run against a real server"),
        }
    }
    all
}

#[test]
fn migrations_run_once_in_order_and_on_every_database() {
    let _alone = alone();
    for (kind, connect) in databases("once") {
        let mut project = Project::new(kind, &connect);
        project.write("001_users.sql", USERS);
        project.write(
            "2_notes.sql",
            "create table migrated_notes (id integer primary key, body varchar(80))",
        );
        project.write("readme.txt", "not a migration");
        assert_eq!(project.states(), r#"["waiting", "waiting"]"#, "{kind}");
        assert_eq!(
            project.migrate().unwrap(),
            r#"["001_users.sql", "2_notes.sql"]"#,
            "{kind}"
        );
        assert_eq!(project.migrate().unwrap(), "[]", "{kind}");
        project.write(
            "010_more.sql",
            "insert into migrated_notes values (1, 'a');\r\ninsert into migrated_notes values (2, 'b')\n",
        );
        assert_eq!(project.states(), r#"["applied", "applied", "waiting"]"#);
        assert_eq!(project.migrate().unwrap(), r#"["010_more.sql"]"#, "{kind}");
        project.write(
            "010_more.sql",
            "insert into migrated_notes values (1, 'a');\ninsert into migrated_notes values (2, 'b')\n",
        );
        assert_eq!(project.migrate().unwrap(), "[]", "{kind}");
        let names = "db.query(\"select name from migrated_users\", [])";
        assert_eq!(project.run(names).unwrap(), r#"[{name: "ada; bo"}]"#);
        let count = "db.one(\"select count(*) as n from migrated_notes\", []).n";
        assert_eq!(project.run(count).unwrap(), "2");

        project.write("001_users.sql", "select 1");
        assert_eq!(
            project.migrate().unwrap_err(),
            "migration 001_users.sql was changed after it was applied; put it back and write a new one"
        );
        std::fs::remove_file(project.folder.join("001_users.sql")).unwrap();
        assert_eq!(
            project.migrate().unwrap_err(),
            "migration 001_users.sql was applied to this database and is not in the folder"
        );
        assert_eq!(project.states(), r#"["missing", "applied", "applied"]"#);
        project.write("001_users.sql", USERS);
        project.write("003_late.sql", "select 1");
        assert_eq!(
            project.migrate().unwrap_err(),
            "migration 003_late.sql comes before 010_more.sql, which is applied already; give it a higher number"
        );
    }
}

#[test]
fn a_migration_that_fails_leaves_nothing_or_says_what_is_left() {
    let _alone = alone();
    for (kind, connect) in databases("fails") {
        let mut project = Project::new(&format!("fails-{kind}"), &connect);
        project.write("001_users.sql", "insert into migrated_missing values (1)");
        let error = project.migrate().unwrap_err();
        assert!(error.starts_with("migration 001_users.sql: "), "{error}");
        assert_eq!(project.states(), r#"["waiting"]"#, "{kind}");

        project.write(
            "001_users.sql",
            &format!("{USERS};\ninsert into migrated_missing values (1)"),
        );
        let error = project.migrate().unwrap_err();
        assert!(error.contains("migrated_missing"), "{error}");
        if connect.starts_with("Mysql") {
            assert!(
                error.ends_with("MySQL keeps what the 2 statements before it did, so undo that by hand, then delete the row of this file from khipu_migrations"),
                "{error}"
            );
            assert_eq!(project.states(), r#"["halfway"]"#);
            assert_eq!(
                project.migrate().unwrap_err(),
                "migration 001_users.sql stopped halfway; undo by hand what it did, then delete its row from khipu_migrations"
            );
            project
                .run("db.execute(\"drop table migrated_users\", [])\ndb.execute(\"delete from khipu_migrations\", [])")
                .unwrap();
        } else {
            project.write("001_users.sql", "select 1; commit");
            assert_eq!(
                project.migrate().unwrap_err(),
                "migration 001_users.sql: it ended the transaction it runs in; leave out begin, commit and rollback"
            );
            project
                .run("db.execute(\"delete from khipu_migrations\", [])")
                .unwrap();
        }
        project.write("001_users.sql", USERS);
        assert_eq!(project.migrate().unwrap(), r#"["001_users.sql"]"#, "{kind}");
    }
}

#[test]
fn servers_that_start_at_once_apply_each_migration_once() {
    let _alone = alone();
    for (kind, connect) in databases("race") {
        let mut project = Project::new(&format!("race-{kind}"), &connect);
        project.write("001_users.sql", USERS);
        for number in 2..8 {
            project.write(
                &format!("00{number}_row.sql"),
                &format!("insert into migrated_users values ({number}, 'row')"),
            );
        }
        if connect.starts_with("Mysql") {
            project.write(
                "007_row.sql",
                "insert into migrated_users values (7, 'row'); do sleep(0.5)",
            );
        }
        let folder = project.folder.to_string_lossy().into_owned();
        let made: usize = std::thread::scope(|scope| {
            let servers: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        let source =
                            format!("Migrate.run({}, \"{folder}\").len()", project.connect);
                        let value = run_in(&mut Interpreter::new(), &source).unwrap().unwrap();
                        value.to_string().parse::<usize>().unwrap()
                    })
                })
                .collect();
            servers.into_iter().map(|one| one.join().unwrap()).sum()
        });
        assert_eq!(made, 7, "{kind}");
        let count = "db.one(\"select count(*) as n from migrated_users\", []).n";
        assert_eq!(project.run(count).unwrap(), "7", "{kind}");
    }
}

#[test]
fn a_folder_with_names_out_of_order_is_an_error() {
    let mut project = Project::new("names", "Sqlite.connect(\":memory:\")");
    project.write("users.sql", "select 1");
    assert_eq!(
        project.migrate().unwrap_err(),
        "migration users.sql should start with a number and '_', as in 001_users.sql"
    );
    std::fs::remove_file(project.folder.join("users.sql")).unwrap();
    project.write("1_a.sql", "select 1");
    project.write("001_b.sql", "select 1");
    assert_eq!(
        project.migrate().unwrap_err(),
        "migration 1_a.sql has the same number as 001_b.sql"
    );
    std::fs::remove_file(project.folder.join("1_a.sql")).unwrap();
    assert_eq!(
        project
            .run("db.transaction(fn(inside: Database) -> any { return Migrate.run(inside, \"FOLDER\") })")
            .unwrap_err(),
        "a transaction cannot hold migrations; each file has one of its own"
    );
}
