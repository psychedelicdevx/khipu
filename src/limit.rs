use crate::value::Native;

pub static NATIVES: [Native; 3] = [
    Native {
        name: "limit_allow#",
        function: allow_native,
    },
    Native {
        name: "limit_shared#",
        function: shared_native,
    },
    Native {
        name: "limit_address#",
        function: address_native,
    },
];

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::borrow::Cow;
    use std::collections::HashMap;
    use std::hash::{BuildHasher, RandomState};
    use std::net::{IpAddr, Ipv6Addr};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Mutex, MutexGuard, OnceLock};
    use std::time::Instant;

    use crate::value::{Value, expect_text as text};

    pub const SHARDS: usize = 32;
    pub const PER_SHARD: usize = 4096;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Outcome {
        pub allowed: bool,
        pub remaining: f64,
        pub retry_after: f64,
    }

    #[derive(Clone, Copy, Debug)]
    pub struct Bucket {
        tokens: f64,
        at: f64,
        rate: f64,
        burst: f64,
    }

    impl Bucket {
        pub fn new(rate: f64, burst: f64, now: f64) -> Bucket {
            Bucket {
                tokens: burst,
                at: now,
                rate,
                burst,
            }
        }

        pub fn take(&mut self, rate: f64, burst: f64, now: f64) -> Outcome {
            self.tokens = (self.tokens + (now - self.at).max(0.0) * rate).min(burst);
            self.at = self.at.max(now);
            self.rate = rate;
            self.burst = burst;
            if self.tokens >= 1.0 {
                self.tokens -= 1.0;
                Outcome {
                    allowed: true,
                    remaining: self.tokens.floor(),
                    retry_after: 0.0,
                }
            } else {
                Outcome {
                    allowed: false,
                    remaining: 0.0,
                    retry_after: ((1.0 - self.tokens) / rate).ceil().max(1.0),
                }
            }
        }

        fn fill(&self, now: f64) -> f64 {
            (self.tokens + (now - self.at).max(0.0) * self.rate) / self.burst
        }
    }

    pub struct Registry {
        shards: Vec<Mutex<HashMap<String, Bucket>>>,
        per_shard: usize,
        hasher: RandomState,
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    impl Registry {
        pub fn new(shards: usize, per_shard: usize) -> Registry {
            Registry {
                shards: (0..shards).map(|_| Mutex::default()).collect(),
                per_shard,
                hasher: RandomState::new(),
            }
        }

        pub fn take(&self, name: &str, key: &str, rate: f64, burst: f64, now: f64) -> Outcome {
            let id = format!("{}:{name}{key}", name.len());
            let shard = self.hasher.hash_one(&id) as usize % self.shards.len();
            let mut buckets = lock(&self.shards[shard]);
            if let Some(bucket) = buckets.get_mut(&id) {
                return bucket.take(rate, burst, now);
            }
            if buckets.len() >= self.per_shard {
                make_room(&mut buckets, now);
            }
            let mut bucket = Bucket::new(rate, burst, now);
            let outcome = bucket.take(rate, burst, now);
            buckets.insert(id, bucket);
            outcome
        }

        pub fn len(&self) -> usize {
            self.shards.iter().map(|shard| lock(shard).len()).sum()
        }

        pub fn is_empty(&self) -> bool {
            self.len() == 0
        }
    }

    fn make_room(buckets: &mut HashMap<String, Bucket>, now: f64) {
        let before = buckets.len();
        buckets.retain(|_, bucket| bucket.fill(now) < 1.0);
        if buckets.len() > before - before / 4 {
            let mut fills: Vec<f64> = buckets.values().map(|bucket| bucket.fill(now)).collect();
            let quarter = (fills.len() / 4).max(1);
            let at = fills.len() - quarter;
            let (_, cut, _) = fills.select_nth_unstable_by(at, f64::total_cmp);
            let cut = *cut;
            let mut dropped = 0;
            buckets.retain(|_, bucket| {
                let fill = bucket.fill(now);
                let keep = fill < cut || (fill == cut && dropped >= quarter);
                if !keep {
                    dropped += 1;
                }
                keep
            });
        }
    }

    pub fn address(ip: &str) -> String {
        match ip.parse::<IpAddr>() {
            Ok(IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
                Some(v4) => v4.to_string(),
                None => {
                    let [a, b, c, d, ..] = v6.segments();
                    format!("{}/64", Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
                }
            },
            _ => ip.to_string(),
        }
    }

    pub fn address_native(args: &[Value]) -> Result<Value, String> {
        Ok(Value::str(&address(text(&args[0], "Limit.check")?)))
    }

    pub fn registry() -> &'static Registry {
        static REGISTRY: OnceLock<Registry> = OnceLock::new();
        REGISTRY.get_or_init(|| Registry::new(SHARDS, PER_SHARD))
    }

    pub fn now() -> f64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64()
    }

    static SHARED: AtomicUsize = AtomicUsize::new(0);
    static FAIL_OPEN: AtomicBool = AtomicBool::new(false);
    static OUTAGES: Outages = Outages::new();

    #[derive(Default)]
    pub struct Outages {
        reported_down: AtomicBool,
        last_second: AtomicU64,
    }

    impl Outages {
        pub const fn new() -> Outages {
            Outages {
                reported_down: AtomicBool::new(false),
                last_second: AtomicU64::new(0),
            }
        }

        pub fn report(&self, down: bool, now: f64) -> bool {
            let second = now as u64 + 1;
            let last = self.last_second.load(Ordering::Relaxed);
            self.reported_down.load(Ordering::Relaxed) != down
                && second > last
                && self
                    .last_second
                    .compare_exchange(last, second, Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok()
                && self.reported_down.swap(down, Ordering::Relaxed) != down
        }
    }
    static LOADED: AtomicBool = AtomicBool::new(false);

    pub const SCRIPT: &str = r"local time = redis.call('TIME')
local now = tonumber(time[1]) * 1000 + math.floor(tonumber(time[2]) / 1000)
local rate = tonumber(ARGV[1]) / 1000
local burst = tonumber(ARGV[2])
local saved = redis.call('HMGET', KEYS[1], 'tokens', 'at')
local tokens = tonumber(saved[1]) or burst
local at = tonumber(saved[2]) or now
tokens = math.min(burst, tokens + math.max(0, now - at) * rate)
local allowed = 0
local wait = 0
if tokens >= 1 then
  tokens = tokens - 1
  allowed = 1
else
  wait = math.ceil((1 - tokens) / rate)
end
redis.call('HSET', KEYS[1], 'tokens', tostring(tokens), 'at', math.max(now, at))
redis.call('PEXPIRE', KEYS[1], math.max(1, math.ceil((burst - tokens) / rate)))
return { allowed, tostring(tokens), wait }
";

    pub fn script_sha() -> &'static str {
        static SHA: OnceLock<String> = OnceLock::new();
        SHA.get_or_init(|| {
            ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, SCRIPT.as_bytes())
                .as_ref()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        })
    }

    fn run_script(
        pool: usize,
        command: &str,
        head: &str,
        key: &str,
        rate: f64,
        burst: f64,
    ) -> Result<Value, String> {
        crate::db::redis_run(&[
            Value::Number(pool as f64),
            Value::str(command),
            Value::list(vec![
                Value::str(head),
                Value::Number(1.0),
                Value::str(key),
                Value::Number(rate),
                Value::Number(burst),
            ]),
            Value::str("value"),
        ])
    }

    pub fn remote(
        pool: usize,
        name: &str,
        key: &str,
        rate: f64,
        burst: f64,
    ) -> Result<Outcome, String> {
        let key = format!("limit:{name}:{key}");
        let reply = if LOADED.load(Ordering::Relaxed) {
            match run_script(pool, "EVALSHA", script_sha(), &key, rate, burst) {
                Err(error) if error.starts_with("redis error NOSCRIPT") => {
                    run_script(pool, "EVAL", SCRIPT, &key, rate, burst)
                }
                other => other,
            }
        } else {
            run_script(pool, "EVAL", SCRIPT, &key, rate, burst)
        }?;
        LOADED.store(true, Ordering::Relaxed);
        let Value::List(items) = &reply else {
            return Err(format!("the limit script answered {reply}, not a list"));
        };
        let items = items.borrow();
        let number = |at: usize| match items.get(at) {
            Some(Value::Number(n)) => Some(n),
            Some(Value::Str(text)) => text.parse().ok(),
            _ => None,
        };
        match (number(0), number(1), number(2)) {
            (Some(allowed), Some(tokens), Some(wait)) => Ok(if allowed == 1.0 {
                Outcome {
                    allowed: true,
                    remaining: tokens.floor(),
                    retry_after: 0.0,
                }
            } else {
                Outcome {
                    allowed: false,
                    remaining: 0.0,
                    retry_after: (wait / 1000.0).ceil().max(1.0),
                }
            }),
            _ => Err(format!(
                "the limit script answered {reply}, not [allowed, tokens, wait]"
            )),
        }
    }

    pub fn shared(pool: usize, fail_open: bool) {
        FAIL_OPEN.store(fail_open, Ordering::Relaxed);
        SHARED.store(pool, Ordering::Relaxed);
        LOADED.store(false, Ordering::Relaxed);
    }

    pub const LONGEST_KEY: usize = 128;
    pub const LONGEST_WAIT: f64 = 1e10;

    pub fn bounded(key: &str) -> Cow<'_, str> {
        if key.len() <= LONGEST_KEY {
            return Cow::Borrowed(key);
        }
        let digest = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
        Cow::Owned(
            std::iter::once("sha256:".to_string())
                .chain(digest.as_ref().iter().map(|byte| format!("{byte:02x}")))
                .collect(),
        )
    }

    pub fn allow(name: &str, key: &str, rate: f64, burst: f64) -> Outcome {
        let key = &*bounded(key);
        match SHARED.load(Ordering::Relaxed) {
            0 => registry().take(name, key, rate, burst, now()),
            pool => shared_allow(
                pool,
                FAIL_OPEN.load(Ordering::Relaxed),
                name,
                key,
                rate,
                burst,
            ),
        }
    }

    pub fn shared_allow(
        pool: usize,
        fail_open: bool,
        name: &str,
        key: &str,
        rate: f64,
        burst: f64,
    ) -> Outcome {
        match remote(pool, name, key, rate, burst) {
            Ok(outcome) => {
                if OUTAGES.report(false, now()) {
                    crate::log::write(crate::log::INFO, "rate limits reach Redis again", &[]);
                }
                outcome
            }
            Err(reason) => {
                if OUTAGES.report(true, now()) {
                    crate::log::write(
                        crate::log::ERROR,
                        if fail_open {
                            "rate limits cannot reach Redis, so every request is allowed until it answers"
                        } else {
                            "rate limits cannot reach Redis, so every request is refused until it answers"
                        },
                        &[crate::log::field("reason", reason)],
                    );
                }
                Outcome {
                    allowed: fail_open,
                    remaining: 0.0,
                    retry_after: if fail_open { 0.0 } else { 1.0 },
                }
            }
        }
    }

    fn number(value: &Value, name: &str, least: f64, wanted: &str) -> Result<f64, String> {
        match value {
            Value::Number(n) if n.is_finite() && *n >= least && *n > 0.0 => Ok(*n),
            Value::Number(n) => Err(format!("'{name}' should be {wanted}, got {n}")),
            other => Err(format!(
                "'{name}' should be a number, got {}",
                other.type_name()
            )),
        }
    }

    pub fn allow_native(args: &[Value]) -> Result<Value, String> {
        let name = text(&args[0], "Limit.allow")?;
        if name.is_empty() || name.contains(':') {
            return Err(format!(
                "'name' should be a word without ':', such as \"login\", got '{name}'"
            ));
        }
        let key = text(&args[1], "Limit.allow")?;
        let rate = number(&args[2], "rate", 0.0, "tokens per second, more than 0")?;
        let burst = number(&args[3], "burst", 1.0, "at least 1")?;
        if burst > LONGEST_WAIT {
            return Err(format!(
                "'burst' should be at most {LONGEST_WAIT}, got {burst}"
            ));
        }
        if burst / rate > LONGEST_WAIT {
            return Err(format!(
                "'rate' should refill 'burst' within {LONGEST_WAIT} seconds, got {rate} a second for a burst of {burst}"
            ));
        }
        let outcome = allow(name, key, rate, burst);
        Ok(Value::record(vec![
            (Rc::from("allowed"), Value::Bool(outcome.allowed)),
            (Rc::from("remaining"), Value::Number(outcome.remaining)),
            (Rc::from("retry_after"), Value::Number(outcome.retry_after)),
            (Rc::from("limit"), Value::Number(burst.floor())),
        ]))
    }

    pub fn shared_native(args: &[Value]) -> Result<Value, String> {
        let pool = match &args[0] {
            Value::Number(n) if n.fract() == 0.0 && *n >= 1.0 => *n as usize,
            other => {
                return Err(format!(
                    "'redis' should be a client made by Redis.connect, got {}",
                    crate::value::brief(other)
                ));
            }
        };
        let fail_open = match &args[1] {
            Value::Record(options) => match options.borrow().get("fail_open") {
                None | Some(Value::Bool(false)) => false,
                Some(Value::Bool(true)) => true,
                Some(other) => {
                    return Err(format!(
                        "'fail_open' should be true or false, got {}",
                        crate::value::brief(other)
                    ));
                }
            },
            other => {
                return Err(format!(
                    "'options' should be a record, got {}",
                    other.type_name()
                ));
            }
        };
        shared(pool, fail_open);
        Ok(Value::None)
    }
}

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[crate::value::Value]) -> Result<crate::value::Value, String> {
    Err("Limit is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as allow_native;
#[cfg(target_arch = "wasm32")]
use unavailable as shared_native;
#[cfg(target_arch = "wasm32")]
use unavailable as address_native;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
