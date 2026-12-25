use std::collections::HashMap;

use super::{Connection, pool, sqlite};
use crate::value::{Value, expect_text};

const HALFWAY: &str = "halfway";
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);

struct File {
    number: u64,
    name: String,
    text: String,
    checksum: String,
}

struct Applied {
    checksum: String,
    at: String,
}

type Done = HashMap<String, Applied>;

pub fn run(args: &[Value]) -> Result<Value, String> {
    let files = files(&args[2])?;
    let mut made = Vec::new();
    with(args, |connection| {
        if matches!(connection, Connection::Mysql(_)) {
            lock_mysql(connection)?;
        }
        for file in waiting(&files, &applied(connection)?)? {
            if once(connection, &files, file)? {
                made.push(Value::str(&file.name));
            }
        }
        Ok(())
    })?;
    Ok(Value::list(made))
}

pub fn status(args: &[Value]) -> Result<Value, String> {
    let files = files(&args[2])?;
    let done = with(args, applied)?;
    let gone = done
        .keys()
        .filter(|name| !files.iter().any(|file| file.name == **name));
    let mut all: Vec<(u64, &str, &str)> = gone
        .map(|name| (number(name).unwrap_or(0), name.as_str(), "missing"))
        .collect();
    for file in &files {
        let state = match done.get(&file.name) {
            None => "waiting",
            Some(applied) if applied.checksum == file.checksum => "applied",
            Some(applied) if applied.checksum == HALFWAY => HALFWAY,
            Some(_) => "changed",
        };
        all.push((file.number, &file.name, state));
    }
    all.sort_unstable();
    let rows = all.into_iter().map(|(_, name, state)| {
        let at = done
            .get(name)
            .map_or(Value::None, |row| Value::str(&row.at));
        Value::record(vec![
            ("name".into(), Value::str(name)),
            ("state".into(), Value::str(state)),
            ("applied".into(), at),
        ])
    });
    Ok(Value::list(rows.collect()))
}

fn with<T>(
    args: &[Value],
    f: impl FnOnce(&mut Connection) -> Result<T, String>,
) -> Result<T, String> {
    if !matches!(args[1], Value::None) {
        return Err(
            "a transaction cannot hold migrations; each file has one of its own".to_string(),
        );
    }
    let id = super::pool_id(&args[0])?;
    let mut connection = pool::take(id)?;
    if let Connection::Sqlite(sqlite) = &connection {
        sqlite.busy_timeout(PATIENCE).map_err(sqlite::failed)?;
    }
    let result = f(&mut connection);
    if let Connection::Sqlite(sqlite) = &connection {
        sqlite.busy_timeout(sqlite::BUSY).map_err(sqlite::failed)?;
        pool::give(id, connection);
    } else {
        pool::forget(id);
        connection.close();
    }
    result
}

fn cell(row: &Value, at: usize) -> String {
    match row {
        Value::Record(fields) => fields
            .borrow()
            .iter()
            .nth(at)
            .map(|(_, value)| value.to_string()),
        _ => None,
    }
    .unwrap_or_default()
}

fn number(name: &str) -> Option<u64> {
    let (digits, _) = name.split_once('_')?;
    let plain = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    plain.then(|| digits.parse().ok()).flatten()
}

fn files(given: &Value) -> Result<Vec<File>, String> {
    let Value::List(items) = given else {
        return Err("'files' should be a list".to_string());
    };
    let mut files = Vec::new();
    for item in items.borrow().iter() {
        let Value::List(pair) = item else {
            return Err("'files' should be a list of names and texts".to_string());
        };
        let pair = pair.borrow().to_vec();
        let name = expect_text(&pair[0], "Migrate")?.to_string();
        let text = expect_text(&pair[1], "Migrate")?.replace("\r\n", "\n");
        let number = number(&name).filter(|_| name.len() <= 255).ok_or_else(|| {
            format!("migration {name} should start with a number and '_', as in 001_users.sql")
        })?;
        let digest = ring::digest::digest(&ring::digest::SHA256, text.as_bytes());
        files.push(File {
            number,
            name,
            text,
            checksum: digest
                .as_ref()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        });
    }
    files.sort_by(|a, b| (a.number, &a.name).cmp(&(b.number, &b.name)));
    if let Some(pair) = files
        .windows(2)
        .find(|pair| pair[0].number == pair[1].number)
    {
        return Err(format!(
            "migration {} has the same number as {}",
            pair[1].name, pair[0].name
        ));
    }
    Ok(files)
}

fn applied(connection: &mut Connection) -> Result<Done, String> {
    const NO_TABLE: [&str; 3] = [
        "postgres error 42P01:",
        "mysql error 1146:",
        "sqlite error: no such table",
    ];
    let rows = match connection.run("select name, checksum, applied from khipu_migrations", &[]) {
        Err(error) if NO_TABLE.iter().any(|text| error.starts_with(text)) => Vec::new(),
        outcome => outcome?.rows()?,
    };
    Ok(rows
        .iter()
        .map(|row| {
            let applied = Applied {
                checksum: cell(row, 1),
                at: cell(row, 2),
            };
            (cell(row, 0), applied)
        })
        .collect())
}

fn waiting<'a>(files: &'a [File], done: &Done) -> Result<Vec<&'a File>, String> {
    let mut names: Vec<&String> = done.keys().collect();
    names.sort_unstable();
    for name in names {
        let checksum = &done[name].checksum;
        if checksum == HALFWAY {
            return Err(format!(
                "migration {name} stopped halfway; undo by hand what it did, then delete its row from khipu_migrations"
            ));
        }
        match files.iter().find(|file| file.name == *name) {
            None => {
                return Err(format!(
                    "migration {name} was applied to this database and is not in the folder"
                ));
            }
            Some(file) if file.checksum != *checksum => {
                return Err(format!(
                    "migration {name} was changed after it was applied; put it back and write a new one"
                ));
            }
            Some(_) => {}
        }
    }
    let last = files.iter().rfind(|file| done.contains_key(&file.name));
    let waiting: Vec<&File> = files
        .iter()
        .filter(|file| !done.contains_key(&file.name))
        .collect();
    if let (Some(first), Some(last)) = (waiting.first(), last)
        && first.number < last.number
    {
        return Err(format!(
            "migration {} comes before {}, which is applied already; give it a higher number",
            first.name, last.name
        ));
    }
    Ok(waiting)
}

fn once(connection: &mut Connection, files: &[File], file: &File) -> Result<bool, String> {
    let mysql = matches!(connection, Connection::Mysql(_));
    if !mysql {
        connection.begin()?;
    }
    let result = (|| {
        if matches!(connection, Connection::Postgres(_)) {
            connection.run("select pg_advisory_xact_lock(461212609653)", &[])?;
        }
        let table = "create table if not exists khipu_migrations (name varchar(255) not null primary key, checksum varchar(64) not null, applied varchar(32) not null)";
        connection.run(table, &[])?;
        let still = waiting(files, &applied(connection)?)?;
        if !still.iter().any(|other| other.name == file.name) {
            return Ok(false);
        }
        if mysql {
            in_steps(connection, file)
        } else {
            at_once(connection, file)
        }
        .map(|()| true)
    })();
    let ended = if mysql || connection.reusable() {
        Ok(())
    } else {
        connection.finish(result.is_ok())
    };
    let done = result?;
    ended.map(|()| done)
}

fn note(connection: &mut Connection, file: &File, checksum: &str) -> Result<(), String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = crate::log::stamp(now.map_or(0, |now| now.as_millis() as u64));
    let row = [&file.name, checksum, &now].map(Value::str);
    let insert = "insert into khipu_migrations (name, checksum, applied) values ($1, $2, $3)";
    connection.run(insert, &row).map(|_| ())
}

fn failed(file: &File, error: &str) -> String {
    format!("migration {}: {error}", file.name)
}

fn at_once(connection: &mut Connection, file: &File) -> Result<(), String> {
    note(connection, file, &file.checksum)?;
    connection
        .script(&file.text)
        .map_err(|(_, error)| failed(file, &error))?;
    if connection.reusable() {
        return Err(format!(
            "migration {}: it ended the transaction it runs in; leave out begin, commit and rollback",
            file.name
        ));
    }
    Ok(())
}

fn in_steps(connection: &mut Connection, file: &File) -> Result<(), String> {
    note(connection, file, HALFWAY)?;
    let name = Value::str(&file.name);
    if let Err((ran, error)) = connection.script(&file.text) {
        if ran > 0 {
            return Err(format!(
                "migration {}: {error}; MySQL keeps what the {ran} statements before it did, so undo that by hand, then delete the row of this file from khipu_migrations",
                file.name
            ));
        }
        connection.run("delete from khipu_migrations where name = $1", &[name])?;
        return Err(failed(file, &error));
    }
    if !connection.reusable() {
        return Err(format!(
            "migration {}: it began a transaction and did not end it",
            file.name
        ));
    }
    let finished = [Value::str(&file.checksum), name];
    let update = "update khipu_migrations set checksum = $1 where name = $2";
    connection.run(update, &finished).map(|_| ())
}

fn lock_mysql(connection: &mut Connection) -> Result<(), String> {
    let seconds = PATIENCE.as_secs();
    let sql = format!(
        "select get_lock(left(concat('khipu_', coalesce(database(), '')), 64), {seconds}) as got"
    );
    let rows = connection.run(&sql, &[])?.rows()?;
    if rows.first().is_none_or(|row| cell(row, 0) != "1") {
        return Err(format!(
            "migrations are still being applied by another program after {seconds} seconds"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
