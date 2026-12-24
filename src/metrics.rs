use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::value::{Native, Value, expect_text as text};

pub static NATIVES: [Native; 6] = [
    Native {
        name: "metrics#",
        function: record_native,
    },
    Native {
        name: "metrics_buckets#",
        function: set_buckets,
    },
    Native {
        name: "metrics_render#",
        function: render_all,
    },
    Native {
        name: "metrics_requests#",
        function: set_requests,
    },
    Native {
        name: "metrics_expose#",
        function: expose,
    },
    Native {
        name: "metrics_route#",
        function: set_route,
    },
];

pub const DEFAULT_BUCKETS: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

const TOTAL: &str = "http_requests_total";
const DURATION: &str = "http_request_duration_seconds";
const IN_FLIGHT: &str = "http_requests_in_flight";

const METHODS: [&str; 9] = [
    "GET", "HEAD", "POST", "PUT", "DELETE", "PATCH", "OPTIONS", "CONNECT", "TRACE",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Counter,
    Gauge,
    Histogram,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Counter => "counter",
            Kind::Gauge => "gauge",
            Kind::Histogram => "histogram",
        }
    }
}

#[derive(Clone)]
enum Series {
    Number(f64),
    Histogram { counts: Vec<u64>, sum: f64 },
}

#[derive(Clone)]
struct Family {
    kind: Kind,
    buckets: Vec<f64>,
    series: BTreeMap<String, Series>,
}

#[derive(Default, Clone)]
pub struct Registry {
    families: BTreeMap<String, Family>,
}

struct Claim {
    kind: Kind,
    buckets: Vec<f64>,
    observed: bool,
}

static CLAIMS: Mutex<BTreeMap<String, Claim>> = Mutex::new(BTreeMap::new());
static GAUGES: Mutex<Registry> = Mutex::new(Registry {
    families: BTreeMap::new(),
});
static SHARDS: Mutex<Vec<Arc<Mutex<Registry>>>> = Mutex::new(Vec::new());
static FAILED: AtomicBool = AtomicBool::new(false);
static RECORDING: AtomicBool = AtomicBool::new(true);
static EXPOSED: OnceLock<String> = OnceLock::new();

thread_local! {
    static ROUTE: RefCell<Option<Value>> = const { RefCell::new(None) };
    static LABELS: RefCell<String> = const { RefCell::new(String::new()) };
    static SHARD: Arc<Mutex<Registry>> = {
        let mut shards = lock(&SHARDS);
        let left = shards.iter().find(|shard| Arc::strong_count(shard) == 1);
        left.cloned().unwrap_or_else(|| {
            let shard = Arc::default();
            shards.push(Arc::clone(&shard));
            shard
        })
    };
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_' || b == b':')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b':')
}

fn valid_label(name: &str) -> bool {
    let mut bytes = name.bytes();
    !name.starts_with("__")
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn escape(value: &str, out: &mut String) {
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
}

pub fn labels(pairs: &mut [(&str, &str)]) -> Result<String, String> {
    pairs.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let mut out = String::new();
    for (i, (name, value)) in pairs.iter().enumerate() {
        if !valid_label(name) {
            return Err(format!(
                "label '{name}' should be letters, digits and underscores, not starting with a digit or two underscores"
            ));
        }
        if i > 0 {
            if pairs[i - 1].0 == *name {
                return Err(format!("label '{name}' is given twice"));
            }
            out.push(',');
        }
        let _ = write!(out, "{name}=\"");
        escape(value, &mut out);
        out.push('"');
    }
    Ok(out)
}

fn number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 { "+Inf" } else { "-Inf" }.to_string()
    } else {
        value.to_string()
    }
}

fn claim(name: &str, kind: Kind, observing: bool) -> Result<Vec<f64>, String> {
    if !valid_name(name) {
        return Err(format!(
            "metric '{name}' should be letters, digits, underscores and colons, not starting with a digit"
        ));
    }
    let mut claims = lock(&CLAIMS);
    let claim = claims.entry(name.to_string()).or_insert_with(|| Claim {
        kind,
        buckets: DEFAULT_BUCKETS.to_vec(),
        observed: false,
    });
    if claim.kind != kind {
        return Err(format!(
            "metric '{name}' is a {}, so it cannot be used as a {}",
            claim.kind.name(),
            kind.name()
        ));
    }
    claim.observed |= observing;
    Ok(claim.buckets.clone())
}

pub fn buckets(name: &str, bounds: Vec<f64>) -> Result<(), String> {
    if bounds.is_empty()
        || bounds.iter().any(|b| !b.is_finite())
        || bounds.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(format!(
            "buckets of '{name}' should be finite numbers in increasing order, at least one"
        ));
    }
    claim(name, Kind::Histogram, false)?;
    let mut claims = lock(&CLAIMS);
    let Some(claim) = claims.get_mut(name) else {
        return Ok(());
    };
    if claim.observed && claim.buckets != bounds {
        return Err(format!(
            "histogram '{name}' has observations already, so its buckets are set before the first"
        ));
    }
    claim.buckets = bounds;
    Ok(())
}

impl Registry {
    fn family(&mut self, name: &str, kind: Kind) -> Result<&mut Family, String> {
        if !self.families.contains_key(name) {
            let buckets = claim(name, kind, true)?;
            self.families.insert(
                name.to_string(),
                Family {
                    kind,
                    buckets,
                    series: BTreeMap::new(),
                },
            );
        }
        let family = self
            .families
            .get_mut(name)
            .unwrap_or_else(|| unreachable!());
        if family.kind != kind {
            return Err(format!(
                "metric '{name}' is a {}, so it cannot be used as a {}",
                family.kind.name(),
                kind.name()
            ));
        }
        Ok(family)
    }

    pub fn record(
        &mut self,
        kind: Kind,
        name: &str,
        labels: &str,
        value: f64,
    ) -> Result<(), String> {
        if kind == Kind::Counter && (value.is_nan() || value < 0.0) {
            return Err(format!(
                "metric '{name}' is a counter, which only goes up, so it cannot add {}",
                number(value)
            ));
        }
        let family = self.family(name, kind)?;
        let buckets = family.buckets.len();
        if !family.series.contains_key(labels) {
            let empty = match kind {
                Kind::Histogram => Series::Histogram {
                    counts: vec![0; buckets + 1],
                    sum: 0.0,
                },
                _ => Series::Number(0.0),
            };
            family.series.insert(labels.to_string(), empty);
        }
        match family.series.get_mut(labels) {
            Some(Series::Number(n)) if kind == Kind::Gauge => *n = value,
            Some(Series::Number(n)) => *n += value,
            Some(Series::Histogram { counts, sum }) => {
                let slot = family
                    .buckets
                    .iter()
                    .position(|&le| value <= le)
                    .unwrap_or(buckets);
                counts[slot] += 1;
                *sum += value;
            }
            None => {}
        }
        Ok(())
    }

    fn adjust(&mut self, name: &str, by: f64) -> Result<(), String> {
        if let Series::Number(n) = self
            .family(name, Kind::Gauge)?
            .series
            .entry(String::new())
            .or_insert(Series::Number(0.0))
        {
            *n += by;
        }
        Ok(())
    }

    fn merge(&mut self, other: &Registry) {
        for (name, theirs) in &other.families {
            let ours = self.families.entry(name.clone()).or_insert_with(|| Family {
                series: BTreeMap::new(),
                ..theirs.clone()
            });
            let agree = ours.kind == theirs.kind && ours.buckets == theirs.buckets;
            debug_assert!(agree, "the claim map let '{name}' differ between shards");
            if !agree {
                continue;
            }
            for (labels, series) in &theirs.series {
                match (ours.series.get_mut(labels), series) {
                    (None, series) => {
                        ours.series.insert(labels.clone(), series.clone());
                    }
                    (Some(Series::Number(a)), Series::Number(b)) => *a += b,
                    (
                        Some(Series::Histogram { counts, sum }),
                        Series::Histogram {
                            counts: more,
                            sum: extra,
                        },
                    ) => {
                        for (count, add) in counts.iter_mut().zip(more) {
                            *count += add;
                        }
                        *sum += extra;
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for (name, family) in &self.families {
            if family.series.is_empty() {
                continue;
            }
            let _ = writeln!(out, "# TYPE {name} {}", family.kind.name());
            for (labels, series) in &family.series {
                match series {
                    Series::Number(n) => sample(&mut out, name, "", labels, "", *n),
                    Series::Histogram { counts, sum } => {
                        let mut seen = 0;
                        for (i, count) in counts.iter().enumerate() {
                            seen += count;
                            let le = family.buckets.get(i).copied().unwrap_or(f64::INFINITY);
                            let bucket = format!("le=\"{}\"", number(le));
                            #[allow(clippy::cast_precision_loss)]
                            sample(&mut out, name, "_bucket", labels, &bucket, seen as f64);
                        }
                        sample(&mut out, name, "_sum", labels, "", *sum);
                        #[allow(clippy::cast_precision_loss)]
                        sample(&mut out, name, "_count", labels, "", seen as f64);
                    }
                }
            }
        }
        out
    }
}

fn sample(out: &mut String, name: &str, suffix: &str, labels: &str, extra: &str, value: f64) {
    out.push_str(name);
    out.push_str(suffix);
    if !labels.is_empty() || !extra.is_empty() {
        out.push('{');
        out.push_str(labels);
        if !labels.is_empty() && !extra.is_empty() {
            out.push(',');
        }
        out.push_str(extra);
        out.push('}');
    }
    out.push(' ');
    out.push_str(&number(value));
    out.push('\n');
}

pub fn record(kind: Kind, name: &str, labels: &str, value: f64) -> Result<(), String> {
    if kind == Kind::Gauge {
        return lock(&GAUGES).record(kind, name, labels, value);
    }
    SHARD.with(|shard| lock(shard).record(kind, name, labels, value))
}

pub fn render() -> String {
    let mut merged = lock(&GAUGES).clone();
    let shards = lock(&SHARDS).clone();
    for shard in shards {
        merged.merge(&lock(&shard));
    }
    merged.render()
}

pub fn recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

pub fn exposed(path: &str) -> bool {
    EXPOSED.get().is_some_and(|exposed| exposed == path)
}

fn reported(result: Result<(), String>) {
    if let Err(message) = result
        && !FAILED.swap(true, Ordering::Relaxed)
    {
        crate::log::write(
            crate::log::ERROR,
            &format!("the server's metrics stopped: {message}"),
            &[],
        );
    }
}

pub fn started() {
    ROUTE.with(|route| route.borrow_mut().take());
    reported(SHARD.with(|shard| lock(shard).adjust(IN_FLIGHT, 1.0)));
}

pub fn finished(method: &str, status: u16, seconds: f64) {
    let route = ROUTE.with(|route| route.borrow_mut().take());
    let route = match &route {
        Some(Value::Str(pattern)) => pattern.as_str(),
        _ => "other",
    };
    let method = if METHODS.contains(&method) {
        method
    } else {
        "other"
    };
    let recorded = LABELS.with_borrow_mut(|labels| {
        labels.clear();
        let _ = write!(labels, "method=\"{method}\",route=\"");
        escape(route, labels);
        labels.push('"');
        let by_route = labels.len();
        let _ = write!(labels, ",status=\"{status}\"");
        SHARD.with(|shard| {
            let mut shard = lock(shard);
            shard.adjust(IN_FLIGHT, -1.0)?;
            shard.record(Kind::Counter, TOTAL, labels, 1.0)?;
            shard.record(Kind::Histogram, DURATION, &labels[..by_route], seconds)
        })
    });
    reported(recorded);
}

fn label_text(value: &Value) -> Result<String, String> {
    let Value::Record(record) = value else {
        return Err(format!(
            "'labels' should be a record, got {}",
            value.type_name()
        ));
    };
    let record = record.borrow();
    let mut pairs = Vec::new();
    for (name, value) in record.iter() {
        match value {
            Value::Str(text) => pairs.push((name.to_string(), text.to_string())),
            other => {
                return Err(format!(
                    "label '{name}' should be a string, got {}",
                    other.type_name()
                ));
            }
        }
    }
    labels(
        &mut pairs
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect::<Vec<_>>(),
    )
}

fn record_native(args: &[Value]) -> Result<Value, String> {
    let kind = match text(&args[0], "Metrics")? {
        "counter" => Kind::Counter,
        "gauge" => Kind::Gauge,
        _ => Kind::Histogram,
    };
    let name = text(&args[1], "Metrics")?;
    if [TOTAL, DURATION, IN_FLIGHT].contains(&name) {
        return Err(format!(
            "metric '{name}' is one the server records itself, so give it another name"
        ));
    }
    if kind == Kind::Histogram
        && matches!(&args[2], Value::Record(record) if record.borrow().get("le").is_some())
    {
        return Err(format!(
            "label 'le' is the bucket of histogram '{name}', so give it another name"
        ));
    }
    let labels = label_text(&args[2])?;
    let Value::Number(value) = args[3] else {
        return Err(format!(
            "'value' should be a number, got {}",
            args[3].type_name()
        ));
    };
    record(kind, name, &labels, value)?;
    Ok(Value::None)
}

fn set_buckets(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "Metrics.buckets")?;
    if [TOTAL, IN_FLIGHT].contains(&name) {
        return Err(format!(
            "metric '{name}' is one the server records itself, so give it another name"
        ));
    }
    let Value::List(items) = &args[1] else {
        return Err(format!(
            "'bounds' should be a list, got {}",
            args[1].type_name()
        ));
    };
    let bounds = items
        .borrow()
        .iter()
        .map(|item| match item {
            Value::Number(n) => Ok(n),
            other => Err(format!(
                "buckets of '{name}' should be numbers, got {}",
                other.type_name()
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    buckets(name, bounds)?;
    Ok(Value::None)
}

fn render_all(_: &[Value]) -> Result<Value, String> {
    Ok(Value::str(&render()))
}

#[cfg(not(target_arch = "wasm32"))]
fn set_requests(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Bool(on) => {
            RECORDING.store(*on, Ordering::Relaxed);
            Ok(Value::None)
        }
        other => Err(format!(
            "Metrics.requests needs true or false, got {}",
            other.type_name()
        )),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn expose(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "Metrics.expose")?;
    if !path.starts_with('/') || path.contains(['?', ' ']) {
        return Err(format!(
            "Metrics.expose needs a path starting with '/' and without a query, got '{path}'"
        ));
    }
    let exposed = EXPOSED.get_or_init(|| path.to_string());
    if *exposed != path {
        return Err(format!(
            "Metrics.expose was given '{exposed}' already, so it cannot also answer '{path}'"
        ));
    }
    Ok(Value::None)
}

fn set_route(args: &[Value]) -> Result<Value, String> {
    ROUTE.with(|route| *route.borrow_mut() = Some(args[0].clone()));
    Ok(Value::None)
}

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[Value]) -> Result<Value, String> {
    Err("the server's metrics are not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as expose;
#[cfg(target_arch = "wasm32")]
use unavailable as set_requests;

#[cfg(test)]
mod tests;
