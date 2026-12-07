use crate::value::Native;

pub static NATIVES: [Native; 5] = [
    Native {
        name: "auth_hash#",
        function: hash_native,
    },
    Native {
        name: "auth_verify#",
        function: verify_native,
    },
    Native {
        name: "auth_token#",
        function: token_native,
    },
    Native {
        name: "auth_equal#",
        function: equal_native,
    },
    Native {
        name: "auth_bearer#",
        function: bearer_native,
    },
];

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use argon2::password_hash::Error as HashError;
    use argon2::{
        Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version,
    };
    use ring::rand::{SecureRandom, SystemRandom};

    use crate::session::url;
    use crate::value::{Value, expect_text as text};

    pub const MEMORY_KIB: u32 = 19 * 1024;
    pub const PASSES: u32 = 2;
    pub const LANES: u32 = 1;
    const MAX_MEMORY_KIB: u32 = 256 * 1024;
    const MAX_PASSES: u32 = 16;
    const MAX_LANES: u32 = 8;
    const SALT_BYTES: usize = 16;

    pub fn random(bytes: &mut [u8]) -> Result<(), String> {
        SystemRandom::new()
            .fill(bytes)
            .map_err(|_| "cannot read random bytes from the operating system".to_string())
    }

    fn hasher(params: Params) -> Argon2<'static> {
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
    }

    pub fn hash_with(password: &str, params: Params) -> Result<String, String> {
        let mut salt = [0u8; SALT_BYTES];
        random(&mut salt)?;
        hasher(params)
            .hash_password_with_salt(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|error| format!("cannot hash the password: {error}"))
    }

    pub fn hash(password: &str) -> Result<String, String> {
        let params = Params::new(MEMORY_KIB, PASSES, LANES, None)
            .map_err(|error| format!("cannot hash the password: {error}"))?;
        hash_with(password, params)
    }

    fn not_a_hash() -> String {
        "'hash' should be a password hash made by Auth.hash, a string like $argon2id$v=19$m=19456,t=2,p=1$salt$hash"
            .to_string()
    }

    pub fn verify(password: &str, hash: &str) -> Result<bool, String> {
        let parsed = PasswordHash::new(hash).map_err(|_| not_a_hash())?;
        if parsed.salt.is_none() || parsed.hash.is_none() {
            return Err(not_a_hash());
        }
        if parsed.algorithm.as_str() != "argon2id" {
            return Err(format!(
                "'hash' was made with {}, and Auth.verify checks only argon2id",
                parsed.algorithm
            ));
        }
        let params = Params::try_from(&parsed).map_err(|_| not_a_hash())?;
        if params.m_cost() > MAX_MEMORY_KIB
            || params.t_cost() > MAX_PASSES
            || params.p_cost() > MAX_LANES
        {
            return Err(format!(
                "'hash' asks for m={},t={},p={}, over the most Auth.verify will spend, m={MAX_MEMORY_KIB},t={MAX_PASSES},p={MAX_LANES}",
                params.m_cost(),
                params.t_cost(),
                params.p_cost()
            ));
        }
        match hasher(Params::default()).verify_password(password.as_bytes(), &parsed) {
            Ok(()) => Ok(true),
            Err(HashError::PasswordInvalid) => Ok(false),
            Err(error) => Err(format!("'hash' cannot be checked: {error}")),
        }
    }

    pub fn token(bytes: &Value) -> Result<String, String> {
        let count = match bytes {
            Value::Number(n) if n.fract() == 0.0 && (16.0..=64.0).contains(n) => *n as usize,
            Value::Number(n) => {
                return Err(format!(
                    "'bytes' should be a whole number from 16 to 64, got {n}"
                ));
            }
            other => {
                return Err(format!(
                    "'bytes' should be a number, got {}",
                    other.type_name()
                ));
            }
        };
        let mut out = vec![0u8; count];
        random(&mut out)?;
        Ok(url(&out))
    }

    pub fn equal(a: &str, b: &str) -> bool {
        a.len() == b.len()
            && std::hint::black_box(
                a.bytes()
                    .zip(b.bytes())
                    .fold(0u8, |differ, (x, y)| differ | (x ^ y)),
            ) == 0
    }

    fn header(headers: &Value, wanted: &str) -> Option<String> {
        let Value::Record(record) = headers else {
            return None;
        };
        record
            .borrow()
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
            .map(|(_, value)| value.to_string())
    }

    pub fn bearer(headers: &Value, key: &crate::jwt::Key, now: f64) -> Result<Value, String> {
        let header =
            header(headers, "authorization").ok_or("the request has no authorization header")?;
        let (scheme, token) = header
            .trim()
            .split_once(' ')
            .ok_or("the authorization header is not 'Bearer <token>'")?;
        if !scheme.eq_ignore_ascii_case("bearer") {
            return Err("the authorization header is not 'Bearer <token>'".to_string());
        }
        crate::jwt::verify(token.trim(), key, now)
    }

    pub fn hash_native(args: &[Value]) -> Result<Value, String> {
        hash(&text(&args[0], "Auth.hash")?).map(|hash| Value::str(&hash))
    }

    pub fn verify_native(args: &[Value]) -> Result<Value, String> {
        verify(
            &text(&args[0], "Auth.verify")?,
            &text(&args[1], "Auth.verify")?,
        )
        .map(Value::Bool)
    }

    pub fn token_native(args: &[Value]) -> Result<Value, String> {
        token(&args[0]).map(|token| Value::str(&token))
    }

    pub fn equal_native(args: &[Value]) -> Result<Value, String> {
        Ok(Value::Bool(equal(
            &text(&args[0], "Auth.equal")?,
            &text(&args[1], "Auth.equal")?,
        )))
    }

    pub fn bearer_native(args: &[Value]) -> Result<Value, String> {
        let key = crate::jwt::key(&args[1])?;
        match bearer(&args[0], &key, crate::jwt::now()?) {
            Ok(claims) => Ok(claims),
            Err(reason) => {
                crate::log::write(
                    crate::log::DEBUG,
                    "bearer token refused",
                    &[crate::log::field("reason", reason)],
                );
                Ok(Value::record(Vec::new()))
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[crate::value::Value]) -> Result<crate::value::Value, String> {
    Err("Auth is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as hash_native;
#[cfg(target_arch = "wasm32")]
use unavailable as verify_native;
#[cfg(target_arch = "wasm32")]
use unavailable as token_native;
#[cfg(target_arch = "wasm32")]
use unavailable as equal_native;
#[cfg(target_arch = "wasm32")]
use unavailable as bearer_native;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
