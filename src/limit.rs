use crate::value::Native;

pub static NATIVES: [Native; 1] = [Native {
    name: "limit_allow#",
    function: allow_native,
}];

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::HashMap;
    use std::hash::{BuildHasher, RandomState};
    use std::rc::Rc;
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

        fn full(&self, now: f64) -> bool {
            self.tokens + (now - self.at).max(0.0) * self.rate >= self.burst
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
        buckets.retain(|_, bucket| !bucket.full(now));
        if buckets.len() > before - before / 4 {
            let mut times: Vec<f64> = buckets.values().map(|bucket| bucket.at).collect();
            let quarter = times.len() / 4;
            let (_, cut, _) = times.select_nth_unstable_by(quarter, f64::total_cmp);
            let cut = *cut;
            buckets.retain(|_, bucket| bucket.at > cut);
        }
    }

    pub fn registry() -> &'static Registry {
        static REGISTRY: OnceLock<Registry> = OnceLock::new();
        REGISTRY.get_or_init(|| Registry::new(SHARDS, PER_SHARD))
    }

    pub fn now() -> f64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_secs_f64()
    }

    pub fn allow(name: &str, key: &str, rate: f64, burst: f64) -> Outcome {
        registry().take(name, key, rate, burst, now())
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
        let key = text(&args[1], "Limit.allow")?;
        let rate = number(&args[2], "rate", 0.0, "tokens per second, more than 0")?;
        let burst = number(&args[3], "burst", 1.0, "at least 1")?;
        let outcome = allow(&name, &key, rate, burst);
        Ok(Value::record(vec![
            (Rc::from("allowed"), Value::Bool(outcome.allowed)),
            (Rc::from("remaining"), Value::Number(outcome.remaining)),
            (Rc::from("retry_after"), Value::Number(outcome.retry_after)),
            (Rc::from("limit"), Value::Number(burst.floor())),
        ]))
    }
}

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[crate::value::Value]) -> Result<crate::value::Value, String> {
    Err("Limit is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as allow_native;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
