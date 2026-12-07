use crate::value::Native;

pub static NATIVES: [Native; 4] = [
    Native {
        name: "session_keys#",
        function: set_keys,
    },
    Native {
        name: "session_key#",
        function: new_key,
    },
    Native {
        name: "session_seal#",
        function: seal_native,
    },
    Native {
        name: "session_open#",
        function: open_native,
    },
];

#[cfg(not(target_arch = "wasm32"))]
pub use sealed::*;

#[cfg(not(target_arch = "wasm32"))]
mod sealed {
    use std::rc::Rc;
    use std::sync::RwLock;

    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
    use ring::rand::{SecureRandom, SystemRandom};

    use crate::encoding::{base64, base64_decode};
    use crate::value::{Fields, Value, expect_text as text};

    pub const NAME: &str = "session";
    pub const MAX_COOKIE: usize = 4096;
    const KEY_BYTES: usize = 32;
    const ID_BYTES: usize = 4;
    const EXPIRY_BYTES: usize = 8;
    const DAY: f64 = 86_400.0;
    const PURPOSE: &[u8] = b"session/1";

    static KEYS: RwLock<Vec<Key>> = RwLock::new(Vec::new());

    pub struct Key {
        id: [u8; ID_BYTES],
        sealing: LessSafeKey,
    }

    pub fn key(written: &str) -> Result<Key, String> {
        let bytes = base64_decode(written.trim()).filter(|bytes| bytes.len() == KEY_BYTES);
        let Some(bytes) = bytes else {
            return Err(
                "a session key should be 32 random bytes written in base64, make one with Session.key() and keep it in the program's configuration"
                    .to_string(),
            );
        };
        let digest = ring::digest::digest(&ring::digest::SHA256, &bytes);
        let mut id = [0; ID_BYTES];
        id.copy_from_slice(&digest.as_ref()[..ID_BYTES]);
        let unbound =
            UnboundKey::new(&AES_256_GCM, &bytes).map_err(|_| "cannot use this session key")?;
        Ok(Key {
            id,
            sealing: LessSafeKey::new(unbound),
        })
    }

    pub fn url(bytes: &[u8]) -> String {
        base64(bytes)
            .trim_end_matches('=')
            .replace('+', "-")
            .replace('/', "_")
    }

    pub fn from_url(text: &str) -> Option<Vec<u8>> {
        if text.contains(['+', '/', '=']) {
            return None;
        }
        let bytes = base64_decode(&text.replace('-', "+").replace('_', "/"))?;
        (url(&bytes) == text).then_some(bytes)
    }

    fn bound(id: [u8; ID_BYTES]) -> Vec<u8> {
        [PURPOSE, &id].concat()
    }

    pub fn seal(
        key: &Key,
        plain: &[u8],
        expires: u64,
        nonce: [u8; NONCE_LEN],
    ) -> Result<String, String> {
        let mut data = expires.to_be_bytes().to_vec();
        data.extend_from_slice(plain);
        key.sealing
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(bound(key.id)),
                &mut data,
            )
            .map_err(|_| "cannot seal the session")?;
        let mut out = key.id.to_vec();
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&data);
        Ok(url(&out))
    }

    pub fn open(keys: &[Key], sealed: &str, now: u64) -> Option<Vec<u8>> {
        let bytes = from_url(sealed)?;
        let (id, rest) = bytes.split_at_checked(ID_BYTES)?;
        let (nonce, data) = rest.split_at_checked(NONCE_LEN)?;
        let key = keys.iter().find(|key| key.id == id)?;
        let mut data = data.to_vec();
        let plain = key
            .sealing
            .open_in_place(
                Nonce::try_assume_unique_for_key(nonce).ok()?,
                Aad::from(bound(key.id)),
                &mut data,
            )
            .ok()?;
        let (expires, json) = plain.split_at_checked(EXPIRY_BYTES)?;
        let expires = u64::from_be_bytes(expires.try_into().ok()?);
        (now < expires).then(|| json.to_vec())
    }

    pub fn seconds(at: std::time::SystemTime) -> Result<u64, String> {
        at.duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_secs())
            .map_err(|_| {
                "the clock reads before 1970, so a session's expiry cannot be checked".to_string()
            })
    }

    fn now() -> Result<u64, String> {
        seconds(std::time::SystemTime::now())
    }

    fn missing() -> String {
        "Session has no keys yet, give it them with Session.keys(...) before reading or writing a session".to_string()
    }

    pub fn set_keys(args: &[Value]) -> Result<Value, String> {
        let Value::List(items) = &args[0] else {
            return Err(format!(
                "'keys' should be a list of strings, got {}",
                args[0].type_name()
            ));
        };
        let keys = items
            .borrow()
            .iter()
            .map(|item| key(&text(&item, "Session.keys")?))
            .collect::<Result<Vec<_>, _>>()?;
        if keys.is_empty() {
            return Err("Session.keys needs at least one key, got an empty list".to_string());
        }
        *KEYS
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = keys;
        Ok(Value::None)
    }

    pub fn new_key(_: &[Value]) -> Result<Value, String> {
        let mut bytes = [0u8; KEY_BYTES];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| "cannot read random bytes for a session key")?;
        Ok(Value::str(&base64(&bytes)))
    }

    pub fn json(session: &Value) -> Result<String, String> {
        let Value::Record(record) = session else {
            return Err(format!(
                "'session' should be a record, got {}",
                session.type_name()
            ));
        };
        let fields = record
            .borrow()
            .iter()
            .map(|(name, value)| {
                crate::http::to_json(value)
                    .map(|json| (name.to_string(), json))
                    .map_err(|error| format!("field '{name}' cannot be kept in a session: {error}"))
            })
            .collect::<Result<serde_json::Map<_, _>, _>>()?;
        Ok(serde_json::Value::Object(fields).to_string())
    }

    fn lifetime(options: &Value) -> Result<(u64, Value), String> {
        let Value::Record(record) = options else {
            return Err(format!(
                "'options' should be a record, got {}",
                options.type_name()
            ));
        };
        let mut fields: Fields = record
            .borrow()
            .iter()
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        let given = fields
            .iter()
            .find(|(name, _)| &**name == "max_age")
            .map(|(_, value)| value.clone());
        let seconds = match given {
            Some(value) => crate::cookie::whole(&value, "max_age")?,
            None => {
                fields.push((Rc::from("max_age"), Value::Number(DAY)));
                DAY as u64
            }
        };
        Ok((seconds, Value::record(fields)))
    }

    pub fn written(
        session: &Value,
        options: &Value,
        key: &Key,
        now: u64,
    ) -> Result<String, String> {
        let plain = json(session)?;
        let (seconds, options) = lifetime(options)?;
        let mut nonce = [0u8; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| "cannot read random bytes for a session")?;
        let sealed = seal(key, plain.as_bytes(), now.saturating_add(seconds), nonce)?;
        let line = crate::cookie::line(NAME, &sealed, &options)?;
        if line.len() > MAX_COOKIE {
            return Err(format!(
                "the session cookie would be {} bytes, over the {MAX_COOKIE} a browser keeps, so keep large data on the server and only its id in the session",
                line.len()
            ));
        }
        Ok(line)
    }

    pub fn seal_native(args: &[Value]) -> Result<Value, String> {
        let keys = KEYS.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = keys.first().ok_or_else(missing)?;
        let line = written(&args[1], &args[2], key, now()?)?;
        drop(keys);
        crate::cookie::appended(&args[0], line)
    }

    pub fn read(keys: &[Key], headers: &Value, now: u64) -> Result<Value, String> {
        let header = crate::cookie::cookie_header(headers);
        let pairs = header
            .map(|header| crate::cookie::parse(&header))
            .unwrap_or_default();
        let Some((_, sealed)) = pairs.iter().find(|(name, _)| name == NAME) else {
            return Ok(Value::record(Vec::new()));
        };
        if keys.is_empty() {
            return Err(missing());
        }
        let found = open(keys, sealed, now)
            .and_then(|json| serde_json::from_slice::<serde_json::Value>(&json).ok())
            .filter(serde_json::Value::is_object);
        Ok(found.map_or_else(|| Value::record(Vec::new()), crate::http::from_json))
    }

    pub fn open_native(args: &[Value]) -> Result<Value, String> {
        let keys = KEYS.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        read(&keys, &args[0], now()?)
    }
}

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[crate::value::Value]) -> Result<crate::value::Value, String> {
    Err("Session is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as set_keys;
#[cfg(target_arch = "wasm32")]
use unavailable as new_key;
#[cfg(target_arch = "wasm32")]
use unavailable as seal_native;
#[cfg(target_arch = "wasm32")]
use unavailable as open_native;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
