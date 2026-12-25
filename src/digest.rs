use crate::value::Native;

pub static NATIVES: [Native; 7] = [
    Native {
        name: "hash#",
        function: hash_native,
    },
    Native {
        name: "hash_start#",
        function: start_native,
    },
    Native {
        name: "hash_add#",
        function: add_native,
    },
    Native {
        name: "hash_finish#",
        function: finish_native,
    },
    Native {
        name: "hash_file#",
        function: file_native,
    },
    Native {
        name: "uuid_v4#",
        function: uuid_v4_native,
    },
    Native {
        name: "uuid_v7#",
        function: uuid_v7_native,
    },
];

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::HashMap;
    use std::io::Read;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::time::{SystemTime, UNIX_EPOCH};

    use ring::{digest, hmac};

    use crate::auth::random;
    use crate::encoding::{expect_data, hex, uuid};
    use crate::stdlib::failed;
    use crate::task::{Endpoint, endpoint};
    use crate::value::{Value, charge, expect_text as text};

    #[derive(Clone)]
    enum Hasher {
        Plain(digest::Context),
        Keyed(hmac::Context),
    }

    impl Hasher {
        fn new(algorithm: &str, key: Option<&[u8]>) -> Result<Hasher, String> {
            let (plain, keyed) = match algorithm {
                "sha256" => (&digest::SHA256, hmac::HMAC_SHA256),
                "sha512" => (&digest::SHA512, hmac::HMAC_SHA512),
                "unsafe_sha1" => (
                    &digest::SHA1_FOR_LEGACY_USE_ONLY,
                    hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
                ),
                other => {
                    return Err(format!(
                        "Hash needs sha256, sha512 or unsafe_sha1 as its algorithm, got {other}"
                    ));
                }
            };
            Ok(match key {
                None => Hasher::Plain(digest::Context::new(plain)),
                Some(key) => Hasher::Keyed(hmac::Context::with_key(&hmac::Key::new(keyed, key))),
            })
        }

        fn add(&mut self, data: &[u8]) {
            match self {
                Hasher::Plain(context) => context.update(data),
                Hasher::Keyed(context) => context.update(data),
            }
        }

        fn finish(self) -> String {
            match self {
                Hasher::Plain(context) => hex(context.finish().as_ref()),
                Hasher::Keyed(context) => hex(context.sign().as_ref()),
            }
        }
    }

    fn hasher(algorithm: &Value, key: &Value) -> Result<Hasher, String> {
        let key = match key {
            Value::List(key) => key.borrow().get(0),
            _ => None,
        };
        let key = match &key {
            Some(key) => Some(expect_data(key, "the key of Hash")?),
            None => None,
        };
        Hasher::new(text(algorithm, "Hash")?, key)
    }

    pub fn hash_native(args: &[Value]) -> Result<Value, String> {
        let mut hasher = hasher(&args[0], &args[1])?;
        hasher.add(expect_data(&args[2], "Hash")?);
        Ok(Value::text(hasher.finish()))
    }

    static STARTED: Mutex<Option<HashMap<u64, Hasher>>> = Mutex::new(None);
    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn started() -> MutexGuard<'static, Option<HashMap<u64, Hasher>>> {
        STARTED.lock().unwrap_or_else(PoisonError::into_inner)
    }

    struct Owner(u64);

    impl Endpoint for Owner {
        fn send(&self, _: &Value) -> Result<bool, String> {
            Err("a hash cannot be sent values".to_string())
        }
        fn close(&self, _: u16, _: &str) {}
        fn protocol(&self) -> Option<String> {
            None
        }
    }

    impl Drop for Owner {
        fn drop(&mut self) {
            if let Some(hashers) = started().as_mut() {
                hashers.remove(&self.0);
            }
        }
    }

    pub fn start_native(args: &[Value]) -> Result<Value, String> {
        let hasher = hasher(&args[0], &args[1])?;
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        started()
            .get_or_insert_with(HashMap::new)
            .insert(id, hasher);
        let owner = Value::Channel(endpoint(|_| Arc::new(Owner(id))));
        Ok(Value::list(vec![Value::Number(id as f64), owner]))
    }

    fn with<T>(id: &Value, run: impl FnOnce(&mut Hasher) -> T) -> Result<T, String> {
        let id = match id {
            Value::Number(id) => *id as u64,
            _ => 0,
        };
        started()
            .as_mut()
            .and_then(|hashers| hashers.get_mut(&id))
            .map(run)
            .ok_or_else(|| "this Hash should be made by Hash.start".to_string())
    }

    pub fn add_native(args: &[Value]) -> Result<Value, String> {
        let data = expect_data(&args[1], "Hash.add")?;
        with(&args[0], |hasher| hasher.add(data))?;
        Ok(Value::None)
    }

    pub fn finish_native(args: &[Value]) -> Result<Value, String> {
        with(&args[0], |hasher| hasher.clone().finish()).map(Value::text)
    }

    pub fn file_native(args: &[Value]) -> Result<Value, String> {
        let mut hasher = hasher(&args[0], &Value::None)?;
        let path = text(&args[1], "Hash.file")?;
        crate::allow::file(path)?;
        let failed = |error| failed("read", path, error);
        let mut file = std::fs::File::open(path).map_err(failed)?;
        let mut piece = vec![0; 1 << 16];
        loop {
            match file.read(&mut piece).map_err(failed)? {
                0 => return Ok(Value::text(hasher.finish())),
                read => {
                    charge(read);
                    hasher.add(&piece[..read]);
                }
            }
        }
    }

    fn versioned(mut bytes: [u8; 16], version: u8) -> Value {
        bytes[6] = bytes[6] & 0x0f | version << 4;
        bytes[8] = bytes[8] & 0x3f | 0x80;
        Value::text(uuid(&bytes))
    }

    pub fn uuid_v4_native(_: &[Value]) -> Result<Value, String> {
        let mut bytes = [0; 16];
        random(&mut bytes)?;
        Ok(versioned(bytes, 4))
    }

    static LAST: AtomicU64 = AtomicU64::new(0);

    pub fn uuid_v7_native(_: &[Value]) -> Result<Value, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "the clock reads before 1970, so Uuid.v7 has no time to give")?;
        let mut bytes = [0; 16];
        random(&mut bytes)?;
        let count = u64::from(u16::from_be_bytes([bytes[0], bytes[1]]) >> 5);
        let fresh = (now.as_millis() as u64) << 12 | count;
        let after = |last: u64| fresh.max(last + 1);
        let stamp = after(LAST.update(Ordering::Relaxed, Ordering::Relaxed, after));
        bytes[..6].copy_from_slice(&(stamp >> 12).to_be_bytes()[2..]);
        bytes[6..8].copy_from_slice(&((stamp & 0xfff) as u16).to_be_bytes());
        Ok(versioned(bytes, 7))
    }

    #[cfg(test)]
    pub fn open() -> Vec<u64> {
        started()
            .iter()
            .flat_map(|all| all.keys().copied())
            .collect()
    }
}

#[cfg(target_arch = "wasm32")]
fn hash_unavailable(_: &[crate::value::Value]) -> Result<crate::value::Value, String> {
    Err("Hash is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
fn uuid_unavailable(_: &[crate::value::Value]) -> Result<crate::value::Value, String> {
    Err("making a Uuid is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use hash_unavailable as hash_native;
#[cfg(target_arch = "wasm32")]
use hash_unavailable as start_native;
#[cfg(target_arch = "wasm32")]
use hash_unavailable as add_native;
#[cfg(target_arch = "wasm32")]
use hash_unavailable as finish_native;
#[cfg(target_arch = "wasm32")]
use hash_unavailable as file_native;
#[cfg(target_arch = "wasm32")]
use uuid_unavailable as uuid_v4_native;
#[cfg(target_arch = "wasm32")]
use uuid_unavailable as uuid_v7_native;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
