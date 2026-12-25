use std::rc::Rc;

use serde_json::Value as Json;

#[cfg(not(target_arch = "wasm32"))]
use crate::value::expect_text as text;
use crate::value::{Fields, Native, Value, charge, expect_str};

pub static NATIVES: [Native; 36] = [
    Native {
        name: "serve#",
        function: serve,
    },
    Native {
        name: "emit#",
        function: emit_chunk,
    },
    Native {
        name: "serve_tls#",
        function: serve_tls,
    },
    Native {
        name: "fetch#",
        function: fetch,
    },
    Native {
        name: "fetch_events#",
        function: events,
    },
    Native {
        name: "request_with#",
        function: request_with,
    },
    Native {
        name: "client#",
        function: client,
    },
    Native {
        name: "client_request#",
        function: client_request,
    },
    Native {
        name: "client_get_all#",
        function: get_all,
    },
    Native {
        name: "client_upload#",
        function: upload,
    },
    Native {
        name: "client_download#",
        function: download,
    },
    Native {
        name: "files#",
        function: files,
    },
    Native {
        name: "channel_closed#",
        function: crate::task::closed,
    },
    Native {
        name: "listen#",
        function: listen,
    },
    Native {
        name: "accept#",
        function: accept,
    },
    Native {
        name: "respond#",
        function: respond,
    },
    Native {
        name: "websocket_request#",
        function: websocket_request,
    },
    Native {
        name: "websocket_protocols#",
        function: websocket_protocols,
    },
    Native {
        name: "websocket_connect#",
        function: websocket_connect,
    },
    Native {
        name: "websocket_protocol#",
        function: websocket_protocol,
    },
    Native {
        name: "form#",
        function: form,
    },
    Native {
        name: "upload_bytes#",
        function: upload_bytes,
    },
    Native {
        name: "upload_save#",
        function: upload_save,
    },
    Native {
        name: "around#",
        function: keep,
    },
    Native {
        name: "headers_with#",
        function: headers_with,
    },
    Native {
        name: "secure#",
        function: secure,
    },
    Native {
        name: "cors_check#",
        function: cors_check,
    },
    Native {
        name: "cors#",
        function: cors,
    },
    Native {
        name: "route_limits#",
        function: route_limits,
    },
    Native {
        name: "parameter_number#",
        function: parameter_number,
    },
    Native {
        name: "parameter_missing#",
        function: parameter_missing,
    },
    Native {
        name: "request_json#",
        function: request_json,
    },
    Native {
        name: "match_path#",
        function: match_path,
    },
    Native {
        name: "json_parse#",
        function: json::parse,
    },
    Native {
        name: "json_stringify#",
        function: json::stringify,
    },
    Native {
        name: "url_join#",
        function: address::join,
    },
];

fn record(pairs: Vec<(String, Value)>) -> Value {
    let fields: Fields = pairs
        .into_iter()
        .map(|(name, value)| (Rc::from(name.as_str()), value))
        .collect();
    Value::record(fields)
}

#[cfg(not(target_arch = "wasm32"))]
fn each_header(
    value: &Value,
    mut visit: impl FnMut(&str, &str) -> Result<(), String>,
) -> Result<(), String> {
    let Value::Record(record) = value else {
        return Ok(());
    };
    for (name, value) in record.borrow().iter() {
        match value {
            Value::Str(text) => visit(name, text)?,
            Value::List(items) => {
                for item in items.borrow().iter() {
                    let Value::Str(text) = &item else {
                        return Err(format!(
                            "header '{name}' is a list, so each item must be a string, got {}",
                            item.type_name()
                        ));
                    };
                    visit(name, text)?;
                }
            }
            other => visit(name, &other.to_string())?,
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn headers(value: &Value) -> Result<Vec<(String, String)>, String> {
    let mut lines = Vec::new();
    each_header(value, |name, value| {
        lines.push((name.to_string(), value.to_string()));
        Ok(())
    })?;
    Ok(lines)
}

pub(crate) fn to_json(value: &Value) -> Result<Json, String> {
    let Some(_guard) = crate::value::Nesting::enter() else {
        return Err(format!(
            "cannot write values nested more than {} levels deep as JSON, does one contain itself?",
            crate::value::MAX_DEPTH
        ));
    };
    Ok(match value {
        Value::None => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 9e15 => Json::from(*n as i64),
        Value::Number(n) => serde_json::Number::from_f64(*n)
            .map(Json::Number)
            .ok_or_else(|| format!("{n} cannot be written as JSON"))?,
        Value::Str(text) => Json::String(text.to_string()),
        Value::List(items) => Json::Array(
            items
                .borrow()
                .iter()
                .map(|item| to_json(&item))
                .collect::<Result<_, _>>()?,
        ),
        Value::Record(fields) => Json::Object(
            fields
                .borrow()
                .iter()
                .map(|(name, value)| Ok((name.to_string(), to_json(value)?)))
                .collect::<Result<_, String>>()?,
        ),
        Value::Instance(instance) => Json::Object(
            instance
                .def
                .fields
                .iter()
                .zip(instance.fields().iter())
                .map(|(name, value)| Ok((name.to_string(), to_json(value)?)))
                .collect::<Result<_, String>>()?,
        ),
        Value::Map(map) => Json::Object(
            map.borrow()
                .iter()
                .map(|(key, value)| match key {
                    Value::Str(key) => Ok((key.to_string(), to_json(value)?)),
                    other => Err(format!(
                        "only a map with string keys can be written as JSON, got the key {other}"
                    )),
                })
                .collect::<Result<_, String>>()?,
        ),
        Value::Set(set) => Json::Array(set.borrow().keys().map(to_json).collect::<Result<_, _>>()?),
        other => return Err(format!("a {} cannot be written as JSON", other.type_name())),
    })
}

pub(crate) fn from_json(json: Json) -> Value {
    match json {
        Json::Null => Value::None,
        Json::Bool(b) => Value::Bool(b),
        Json::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        Json::String(text) => Value::str(&text),
        Json::Array(items) => Value::list(items.into_iter().map(from_json).collect()),
        Json::Object(fields) => record(
            fields
                .into_iter()
                .map(|(name, value)| (name, from_json(value)))
                .collect(),
        ),
    }
}

fn match_path(args: &[Value]) -> Result<Value, String> {
    let pattern = expect_str(&args[0], "match_path")?;
    let path = expect_str(&args[1], "match_path")?;
    charge(pattern.len() + path.len());
    let mut params = Vec::new();
    let (mut want, mut got) = (pattern.split('/'), path.split('/'));
    loop {
        match (want.next(), got.next()) {
            (None, None) => return Ok(Value::list(params)),
            (Some(segment), Some(part)) => match segment.strip_prefix(':') {
                Some(name) => params.push(Value::list(vec![Value::str(name), Value::str(part)])),
                None if segment == part => {}
                None => return Ok(Value::None),
            },
            _ => return Ok(Value::None),
        }
    }
}

fn websocket_protocol(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Channel(channel) => {
            Ok(crate::task::protocol(channel).map_or(Value::None, |name| Value::str(&name)))
        }
        other => Err(format!(
            "protocol needs a channel, got {}",
            other.type_name()
        )),
    }
}

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[Value]) -> Result<Value, String> {
    Err("Http is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as fetch;
#[cfg(target_arch = "wasm32")]
use unavailable as events;
#[cfg(target_arch = "wasm32")]
use unavailable as files;
#[cfg(target_arch = "wasm32")]
use unavailable as request_with;
#[cfg(target_arch = "wasm32")]
use unavailable as client;
#[cfg(target_arch = "wasm32")]
use unavailable as client_request;
#[cfg(target_arch = "wasm32")]
use unavailable as get_all;
#[cfg(target_arch = "wasm32")]
use unavailable as upload;
#[cfg(target_arch = "wasm32")]
use unavailable as download;
#[cfg(target_arch = "wasm32")]
use unavailable as keep;
#[cfg(target_arch = "wasm32")]
use unavailable as headers_with;
#[cfg(target_arch = "wasm32")]
use unavailable as secure;
#[cfg(target_arch = "wasm32")]
use unavailable as cors_check;
#[cfg(target_arch = "wasm32")]
use unavailable as cors;
#[cfg(target_arch = "wasm32")]
use unavailable as route_limits;
#[cfg(target_arch = "wasm32")]
use unavailable as parameter_number;
#[cfg(target_arch = "wasm32")]
use unavailable as parameter_missing;
#[cfg(target_arch = "wasm32")]
use unavailable as request_json;
#[cfg(target_arch = "wasm32")]
use unavailable as listen;
#[cfg(target_arch = "wasm32")]
use unavailable as accept;
#[cfg(target_arch = "wasm32")]
use unavailable as respond;
#[cfg(target_arch = "wasm32")]
use unavailable as serve;
#[cfg(target_arch = "wasm32")]
use unavailable as emit_chunk;
#[cfg(target_arch = "wasm32")]
use unavailable as serve_tls;
#[cfg(target_arch = "wasm32")]
use unavailable as websocket_request;
#[cfg(target_arch = "wasm32")]
use unavailable as websocket_protocols;
#[cfg(target_arch = "wasm32")]
use unavailable as websocket_connect;

#[cfg(target_arch = "wasm32")]
use unavailable as form;
#[cfg(target_arch = "wasm32")]
use unavailable as upload_bytes;
#[cfg(target_arch = "wasm32")]
use unavailable as upload_save;

#[cfg(not(target_arch = "wasm32"))]
use around::{
    cors, cors_check, headers_with, keep, parameter_missing, parameter_number, request_json,
    route_limits, secure,
};
#[cfg(not(target_arch = "wasm32"))]
use client::{client, download, get_all, request as client_request, request_with, upload};
#[cfg(not(target_arch = "wasm32"))]
use form::{parse as form, upload_bytes, upload_save};
#[cfg(not(target_arch = "wasm32"))]
pub use server::{
    accept, begin_shutdown, drain, drain_for_exit, emit_chunk, ends_on_signals, events, fetch,
    files, forget_shutdown, is_shutdown, listen, respond, serve, serve_tls, skip_serving,
    websocket_connect, websocket_protocols, websocket_request,
};

pub use refusal::{late, left};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use server::{shutdown_flag, skipped};

pub(crate) mod json;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod testing;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
mod around;

#[cfg(not(target_arch = "wasm32"))]
mod body;

#[cfg(not(target_arch = "wasm32"))]
mod client;

#[cfg(not(target_arch = "wasm32"))]
mod events;

#[cfg(not(target_arch = "wasm32"))]
mod files;

#[cfg(not(target_arch = "wasm32"))]
mod form;

mod refusal;

mod address;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod tls;

#[cfg(not(target_arch = "wasm32"))]
mod request;

#[cfg(not(target_arch = "wasm32"))]
mod response;

#[cfg(not(target_arch = "wasm32"))]
mod websocket;

#[cfg(not(target_arch = "wasm32"))]
mod server;
