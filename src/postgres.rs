use crate::value::{Native, Value};

pub static NATIVES: [Native; 3] = [
    Native {
        name: "db_connect#",
        function: connect,
    },
    Native {
        name: "db_run#",
        function: run,
    },
    Native {
        name: "db_close#",
        function: close,
    },
];

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[Value]) -> Result<Value, String> {
    Err("Postgres is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as connect;
#[cfg(target_arch = "wasm32")]
use unavailable as run;
#[cfg(target_arch = "wasm32")]
use unavailable as close;

#[cfg(not(target_arch = "wasm32"))]
fn pool_id(value: &Value) -> Result<usize, String> {
    match value {
        Value::Number(n) if n.fract() == 0.0 && *n >= 0.0 => Ok(*n as usize),
        other => Err(format!(
            "a database handle should be a number, got {}",
            other.type_name()
        )),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn connect(args: &[Value]) -> Result<Value, String> {
    let url = crate::value::expect_text(&args[0], "Postgres.connect")?;
    Ok(Value::Number(pool::connect(&url)? as f64))
}

#[cfg(not(target_arch = "wasm32"))]
fn run(args: &[Value]) -> Result<Value, String> {
    let id = pool_id(&args[0])?;
    let sql = crate::value::expect_text(&args[2], "query")?;
    let params = match &args[3] {
        Value::List(items) => types::params(&items.borrow().to_vec())?,
        other => {
            return Err(format!(
                "'params' should be a list, got {}",
                other.type_name()
            ));
        }
    };
    let mut connection = pool::take(id)?;
    let outcome = connection.run(&sql, &params);
    pool::give(id, connection);
    shape(&outcome?, &args[4])
}

#[cfg(not(target_arch = "wasm32"))]
fn shape(outcome: &connection::Outcome, mode: &Value) -> Result<Value, String> {
    match mode {
        Value::Str(mode) if mode.as_str() == "count" => {
            Ok(Value::Number(connection::affected(&outcome.tag)))
        }
        Value::Str(mode) if mode.as_str() == "one" => {
            let mut rows = types::rows(outcome)?;
            if rows.len() != 1 {
                return Err(format!("one expected exactly one row, got {}", rows.len()));
            }
            Ok(rows.remove(0))
        }
        _ => Ok(Value::list(types::rows(outcome)?)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn close(args: &[Value]) -> Result<Value, String> {
    pool::close(pool_id(&args[0])?)?;
    Ok(Value::None)
}

#[cfg(not(target_arch = "wasm32"))]
mod connection;

#[cfg(not(target_arch = "wasm32"))]
mod messages;

#[cfg(not(target_arch = "wasm32"))]
mod pool;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
mod types;
