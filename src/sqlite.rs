use std::ffi::{CStr, c_char, c_int, c_void};
use std::rc::Rc;
use std::time::Duration;

use rusqlite::limits::Limit;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, ffi};

use crate::value::{Fields, Value};

pub const MEMORY: &str = ":memory:";

const REACHING_OUT: [&[u8]; 3] = [
    b"temp_store_directory",
    b"data_store_directory",
    b"lock_proxy_file",
];

pub const ENDED: &str = "the transaction had already ended: a commit or rollback ran inside it, or SQLite rolled it back after an error";

pub const BUSY: Duration = Duration::from_secs(5);

pub fn open(path: &str) -> Result<Connection, String> {
    let mut place = std::borrow::Cow::from(path);
    if crate::allow::restricted() && path != MEMORY {
        crate::allow::file(path)?;
        if path.starts_with("file:") {
            place = format!("./{path}").into();
        }
    }
    let connection = Connection::open(&*place).map_err(|error| {
        let reason = error.to_string();
        let reason = reason.trim_end_matches(&format!(": {path}"));
        format!("could not open the database at {path}: {reason}")
    })?;
    connection.busy_timeout(BUSY).map_err(failed)?;
    if crate::allow::restricted() {
        connection
            .set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)
            .map_err(failed)?;
        // SAFETY: the connection is open, and `stay` is given no data that could be gone.
        let set = unsafe {
            ffi::sqlite3_set_authorizer(connection.handle(), Some(stay), std::ptr::null_mut())
        };
        if set != ffi::SQLITE_OK {
            return Err(format!(
                "sqlite error: could not limit the database at {path}"
            ));
        }
    }
    Ok(connection)
}

unsafe extern "C" fn stay(
    _: *mut c_void,
    action: c_int,
    name: *const c_char,
    _: *const c_char,
    _: *const c_char,
    _: *const c_char,
) -> c_int {
    if action != ffi::SQLITE_PRAGMA || name.is_null() {
        return ffi::SQLITE_OK;
    }
    // SAFETY: for a pragma SQLite gives its name, which ends with a zero and outlives this call.
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    if REACHING_OUT
        .iter()
        .any(|one| name.eq_ignore_ascii_case(one))
    {
        ffi::SQLITE_DENY
    } else {
        ffi::SQLITE_OK
    }
}

pub fn failed(error: rusqlite::Error) -> String {
    format!("sqlite error: {error}")
}

pub fn run(
    connection: &Connection,
    sql: &str,
    params: &[Value],
) -> Result<(Vec<Value>, f64), String> {
    let mut statement = connection.prepare_cached(sql).map_err(failed)?;
    if statement.parameter_count() != params.len() {
        return Err(format!(
            "the query has {} parameters, got {}",
            statement.parameter_count(),
            params.len()
        ));
    }
    for (index, value) in params.iter().enumerate() {
        let name = format!("${}", index + 1);
        let Some(at) = statement.parameter_index(&name).map_err(failed)? else {
            return Err(format!(
                "the query has no {name}; parameters are written $1, $2 and so on"
            ));
        };
        let value = param(value).map_err(|kind| {
            format!("parameter {name} is a {kind}, which cannot be sent to the database")
        })?;
        statement.raw_bind_parameter(at, value).map_err(failed)?;
    }
    let answers = statement.column_count() > 0;
    let before = connection.total_changes();
    let mut columns = Vec::new();
    let mut found = Vec::new();
    let mut rows = statement.raw_query();
    while let Some(row) = rows.next().map_err(failed)? {
        if found.is_empty() {
            columns = columns_of(connection, sql)?;
        }
        let fields: Fields = columns
            .iter()
            .enumerate()
            .map(|(index, (name, boolean))| {
                let raw = row.get_ref(index).map_err(failed)?;
                Ok((name.clone(), cell(raw, *boolean, name)?))
            })
            .collect::<Result<_, String>>()?;
        found.push(Value::record(fields));
    }
    let count = if answers {
        found.len() as f64
    } else if connection.total_changes() == before {
        0.0
    } else {
        connection.changes() as f64
    };
    Ok((found, count))
}

fn columns_of(connection: &Connection, sql: &str) -> Result<Vec<(Rc<str>, bool)>, String> {
    // SAFETY: the connection is open, and `run` holds the statement with this text that has given a
    // row and is not done, so that statement and its texts stay as they are until its next row.
    unsafe {
        let text = |at: *const c_char| {
            if at.is_null() {
                b"".as_slice()
            } else {
                CStr::from_ptr(at).to_bytes()
            }
        };
        let mut statement = std::ptr::null_mut();
        loop {
            statement = ffi::sqlite3_next_stmt(connection.handle(), statement);
            if statement.is_null() {
                return Err("sqlite error: the names of the columns are gone".to_string());
            }
            let own = text(ffi::sqlite3_sql(statement));
            if !own.is_empty()
                && ffi::sqlite3_stmt_busy(statement) != 0
                && sql.trim().as_bytes().starts_with(own)
            {
                break;
            }
        }
        Ok((0..ffi::sqlite3_column_count(statement))
            .map(|column| {
                let name = text(ffi::sqlite3_column_name(statement, column));
                let declared = text(ffi::sqlite3_column_decltype(statement, column));
                let boolean = declared.eq_ignore_ascii_case(b"boolean")
                    || declared.eq_ignore_ascii_case(b"bool");
                (Rc::from(String::from_utf8_lossy(name)), boolean)
            })
            .collect())
    }
}

fn cell(raw: ValueRef, boolean: bool, column: &str) -> Result<Value, String> {
    Ok(match raw {
        ValueRef::Null => Value::None,
        ValueRef::Integer(0) if boolean => Value::Bool(false),
        ValueRef::Integer(1) if boolean => Value::Bool(true),
        ValueRef::Integer(n) if boolean => {
            return Err(format!("column '{column}' should be a bool, got '{n}'"));
        }
        ValueRef::Integer(n) => Value::Number(n as f64),
        ValueRef::Real(n) => Value::Number(n),
        ValueRef::Text(text) => Value::str(&String::from_utf8_lossy(text)),
        ValueRef::Blob(bytes) => Value::Bytes(Rc::new(bytes.to_vec())),
    })
}

fn param(value: &Value) -> Result<Sql, &'static str> {
    Ok(match value {
        Value::None => Sql::Null,
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 9.2e18 => Sql::Integer(*n as i64),
        Value::Number(n) => Sql::Real(*n),
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Str(text) => Sql::Text(text.to_string()),
        Value::Bytes(bytes) => Sql::Blob(bytes.to_vec()),
        Value::List(_) | Value::Record(_) | Value::Instance(_) => {
            Sql::Text(crate::http::json::write(value).map_err(|_| value.type_name())?)
        }
        other => return Err(other.type_name()),
    })
}

pub fn finish(connection: &Connection, commit: bool) -> Result<(), String> {
    if !commit {
        return connection.execute_batch("rollback").map_err(failed);
    }
    if connection.is_autocommit() {
        return Err(
            "the transaction had already ended, by a commit or rollback run inside it".to_string(),
        );
    }
    connection.execute_batch("commit").map_err(|error| {
        let _ = connection.execute_batch("rollback");
        failed(error)
    })
}

#[cfg(test)]
mod tests;
