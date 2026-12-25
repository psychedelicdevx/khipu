use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use super::body::Body;
use super::form::header;
use super::refusal;
use crate::value::{Fields, Value, expect_text as text};

const CORS: [&str; 6] = [
    "origins",
    "methods",
    "headers",
    "exposes",
    "credentials",
    "max_age",
];
const METHODS: &str = "GET, HEAD, POST, PUT, PATCH, DELETE";
const SECURE: [(&str, &str); 5] = [
    ("x-content-type-options", "nosniff"),
    ("x-frame-options", "DENY"),
    ("referrer-policy", "strict-origin-when-cross-origin"),
    ("cross-origin-opener-policy", "same-origin"),
    ("strict-transport-security", "max-age=31536000"),
];
const LONGEST: f64 = 86400.0;
const SHOWN: usize = 100;

thread_local! {
    static AROUND: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn begin() {
    AROUND.with_borrow_mut(Vec::clear);
}

pub(super) fn around() -> Value {
    AROUND
        .take()
        .iter()
        .fold(Value::record(Vec::new()), |all, more| joined(&all, more))
}

pub fn keep(args: &[Value]) -> Result<Value, String> {
    AROUND.with_borrow_mut(|around| around.push(args[0].clone()));
    Ok(Value::None)
}

pub fn headers_with(args: &[Value]) -> Result<Value, String> {
    Ok(joined(&args[0], &args[1]))
}

fn joined(headers: &Value, more: &Value) -> Value {
    let (Value::Record(headers), Value::Record(more)) = (headers, more) else {
        return headers.clone();
    };
    let mut all: Fields = headers
        .borrow()
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    for (name, value) in more.borrow().iter() {
        match all.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
            None => all.push((name.clone(), value.clone())),
            Some((_, own)) if &**name == "vary" => *own = Value::str(&format!("{own}, {value}")),
            Some(_) => {}
        }
    }
    Value::record(all)
}

pub fn secure(args: &[Value]) -> Result<Value, String> {
    let Value::Record(own) = &args[0] else {
        return Err(format!(
            "'headers' should be a record, got {}",
            args[0].type_name()
        ));
    };
    let own = own.borrow();
    let own: Fields = own.iter().map(|(n, v)| (n.clone(), v.clone())).collect();
    let mut all: Fields = SECURE
        .iter()
        .filter(|(name, _)| !own.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)))
        .map(|(name, value)| (Rc::from(*name), Value::str(value)))
        .collect();
    all.extend(own.into_iter().filter(|(_, v)| !matches!(v, Value::None)));
    Ok(Value::record(all))
}

#[derive(Default)]
struct Cors {
    any: bool,
    origins: Vec<String>,
    methods: Option<String>,
    headers: Option<String>,
    exposes: Option<String>,
    credentials: bool,
    max_age: f64,
}

impl Cors {
    fn of(options: &Value) -> Result<Cors, String> {
        let Value::Record(options) = options else {
            return Err(format!(
                "'options' should be a record, got {}",
                options.type_name()
            ));
        };
        let mut cors = Cors {
            max_age: 600.0,
            ..Cors::default()
        };
        for (name, value) in options.borrow().iter() {
            match (&**name, value) {
                ("origins", Value::Str(any)) if any.as_str() == "*" => cors.any = true,
                ("origins", value) => cors.origins = names(name, value)?,
                ("methods", value) => cors.methods = Some(names(name, value)?.join(", ")),
                ("headers", value) => cors.headers = Some(names(name, value)?.join(", ")),
                ("exposes", value) => cors.exposes = Some(names(name, value)?.join(", ")),
                ("credentials", Value::Bool(on)) => cors.credentials = *on,
                ("credentials", value) => {
                    return Err(format!(
                        "'credentials' should be a bool, got {}",
                        value.type_name()
                    ));
                }
                ("max_age", Value::Number(seconds)) if *seconds >= 0.0 && seconds.is_finite() => {
                    cors.max_age = seconds.floor();
                }
                ("max_age", value) => {
                    return Err(format!(
                        "'max_age' should be a number of seconds from 0 up, got {value:?}"
                    ));
                }
                (other, _) => {
                    return Err(format!(
                        "Http.cors has no option '{other}', the options are {}",
                        CORS.join(", ")
                    ));
                }
            }
        }
        if !cors.any && cors.origins.is_empty() {
            return Err(
                "Http.cors needs the option origins, a list of origins or \"*\"".to_string(),
            );
        }
        if cors.any && cors.credentials {
            return Err(
                "Http.cors needs a list of origins to allow credentials, \"*\" is not enough"
                    .to_string(),
            );
        }
        if let Some(wrong) = cors.origins.iter().find(|origin| !is_origin(origin)) {
            return Err(format!(
                "'origins' should hold origins such as https://example.com, got '{wrong}'"
            ));
        }
        Ok(cors)
    }
}

fn is_origin(origin: &str) -> bool {
    origin.split_once("://").is_some_and(|(scheme, host)| {
        !scheme.is_empty() && !host.is_empty() && !host.contains(['/', ' ', '*', ',', '\r', '\n'])
    })
}

fn names(option: &str, value: &Value) -> Result<Vec<String>, String> {
    let wrong = |got: &Value| {
        format!(
            "'{option}' should be a list of strings, got {}",
            got.type_name()
        )
    };
    let Value::List(items) = value else {
        return Err(wrong(value));
    };
    let items = items.borrow();
    items
        .iter()
        .map(|item| match &item {
            Value::Str(name) => Ok(name.to_string()),
            other => Err(wrong(other)),
        })
        .collect()
}

pub fn cors_check(args: &[Value]) -> Result<Value, String> {
    Cors::of(&args[0]).map(|_| Value::None)
}

pub fn cors(args: &[Value]) -> Result<Value, String> {
    let cors = Cors::of(&args[0])?;
    let method = text(&args[1], "Http.cors")?;
    let origin = header(&args[2], "origin");
    let wanted = header(&args[2], "access-control-request-method");
    let preflight = method == "OPTIONS" && origin.is_some() && wanted.is_some();
    let mut headers: Fields = Vec::new();
    let mut add = |name: &str, value: &str| headers.push((Rc::from(name), Value::str(value)));
    let origin = origin.filter(|origin| cors.any || cors.origins.contains(origin));
    if cors.any {
        add("access-control-allow-origin", "*");
    } else {
        add("vary", "origin");
        if let Some(origin) = &origin {
            add("access-control-allow-origin", origin);
        }
    }
    if origin.is_some() {
        if cors.credentials {
            add("access-control-allow-credentials", "true");
        }
        if preflight {
            let methods = cors.methods.as_deref().unwrap_or(METHODS);
            add("access-control-allow-methods", methods);
            let asked = header(&args[2], "access-control-request-headers");
            if let Some(allowed) = cors.headers.or(asked) {
                add("access-control-allow-headers", &allowed);
            }
            add("access-control-max-age", &cors.max_age.to_string());
        } else if let Some(exposes) = &cors.exposes {
            add("access-control-expose-headers", exposes);
        }
    }
    Ok(Value::list(vec![
        Value::Bool(preflight),
        Value::record(headers),
    ]))
}

pub fn route_limits(args: &[Value]) -> Result<Value, String> {
    match &args[1] {
        Value::None => {}
        Value::Number(most) if *most >= 0.0 && most.fract() == 0.0 => {
            let Value::Instance(request) = &args[0] else {
                return Err(format!(
                    "a route needs a Request, got {}",
                    args[0].type_name()
                ));
            };
            let len = Body::of(request).len();
            if len as f64 > *most {
                return Err(refusal::refuse(
                    413,
                    format!("the body may have at most {most} bytes, got {len}"),
                ));
            }
        }
        other => {
            return Err(format!(
                "'max_body' of a route should be a whole number from 0 up, got {other:?}"
            ));
        }
    }
    match &args[2] {
        Value::None => {}
        Value::Number(seconds) if *seconds > 0.0 && *seconds <= LONGEST => {
            if !crate::record::replaying() {
                refusal::until(Some(Duration::from_secs_f64(*seconds)));
            }
        }
        other => {
            return Err(format!(
                "'timeout' of a route should be a number of seconds above 0 and up to 86400, got {other:?}"
            ));
        }
    }
    Ok(Value::None)
}

pub fn parameter_number(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "parameter")?;
    let given = text(&args[1], "parameter")?;
    let number = given.trim().parse::<f64>().ok();
    number
        .filter(|number| number.is_finite())
        .map(Value::Number)
        .ok_or_else(|| {
            let shown: String = given.chars().take(SHOWN).collect();
            refusal::refuse(
                400,
                format!("the parameter '{name}' should be a number, got '{shown}'"),
            )
        })
}

pub fn parameter_missing(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "Request.param")?;
    Err(format!("the route has no parameter '{name}'"))
}

pub fn request_json(args: &[Value]) -> Result<Value, String> {
    super::json::parse(args).map_err(|message| refusal::refuse(400, message))
}
