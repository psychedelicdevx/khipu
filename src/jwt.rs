use crate::value::Native;

pub static NATIVES: [Native; 3] = [
    Native {
        name: "jwt_sign#",
        function: sign_native,
    },
    Native {
        name: "jwt_verify#",
        function: verify_native,
    },
    Native {
        name: "jwt_keypair#",
        function: keypair_native,
    },
];

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::rc::Rc;

    use ring::hmac;
    use ring::rand::SystemRandom;
    use ring::signature::{
        ECDSA_P256_SHA256_FIXED, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair,
        UnparsedPublicKey,
    };
    use serde_json::{Map, Value as Json};

    use crate::encoding::{base64, base64_decode};
    use crate::session::{from_url, url};
    use crate::value::{Value, expect_text as text};

    pub const SKEW: f64 = 60.0;
    const MIN_SECRET: usize = 32;
    const SPKI_PREFIX: [u8; 26] = [
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    const POINT_BYTES: usize = 65;

    pub struct Key {
        algorithm: &'static str,
        material: String,
        kid: Option<String>,
    }

    pub fn key(value: &Value) -> Result<Key, String> {
        let Value::Record(record) = value else {
            return Err(format!(
                "'key' should be a record, got {}",
                value.type_name()
            ));
        };
        let mut found: Vec<(&'static str, String)> = Vec::new();
        let mut kid = None;
        for (name, field) in record.borrow().iter() {
            match &**name {
                "hs256" => found.push(("HS256", text(field, "the key's hs256")?.to_string())),
                "es256" => found.push(("ES256", text(field, "the key's es256")?.to_string())),
                "kid" => kid = Some(text(field, "the key's kid")?.to_string()),
                other => {
                    return Err(format!(
                        "'key' has a field '{other}', and a key is {{ hs256: secret }} or {{ es256: key }} with an optional kid"
                    ));
                }
            }
        }
        let Some((algorithm, material)) = found.pop().filter(|_| found.is_empty()) else {
            return Err(
                "'key' should name one algorithm, hs256 or es256, as in { hs256: secret }"
                    .to_string(),
            );
        };
        if algorithm == "HS256" && material.len() < MIN_SECRET {
            return Err(format!(
                "an hs256 secret should be at least {MIN_SECRET} bytes, got {}, make one with Auth.token(32)",
                material.len()
            ));
        }
        Ok(Key {
            algorithm,
            material,
            kid,
        })
    }

    fn der(written: &str) -> Option<(Option<&str>, Vec<u8>)> {
        let written = written.trim();
        let Some(rest) = written.strip_prefix("-----BEGIN ") else {
            return base64_decode(written).map(|bytes| (None, bytes));
        };
        let (label, body) = rest.split_once("-----")?;
        let body = body.split("-----END ").next()?;
        let joined: String = body.split_whitespace().collect();
        base64_decode(&joined).map(|bytes| (Some(label), bytes))
    }

    fn private_key(written: &str) -> Result<EcdsaKeyPair, String> {
        let wrong = || {
            "an es256 key for signing should be a P-256 private key in PKCS#8, as PEM or base64, make a pair with Jwt.keypair()".to_string()
        };
        let (label, bytes) = der(written).ok_or_else(wrong)?;
        if label == Some("EC PRIVATE KEY") {
            return Err("an es256 key in SEC1 form, BEGIN EC PRIVATE KEY, should be converted to PKCS#8 with openssl pkcs8 -topk8 -nocrypt".to_string());
        }
        if label.is_some_and(|label| label != "PRIVATE KEY") {
            return Err(wrong());
        }
        EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &bytes,
            &SystemRandom::new(),
        )
        .map_err(|_| wrong())
    }

    fn public_key(written: &str) -> Result<Vec<u8>, String> {
        let wrong = || {
            "an es256 key for verifying should be a P-256 public key, the raw point or SPKI, as PEM or base64, or its private key".to_string()
        };
        let (label, bytes) = der(written).ok_or_else(wrong)?;
        if label == Some("PRIVATE KEY") {
            return private_key(written).map(|pair| pair.public_key().as_ref().to_vec());
        }
        if label.is_some_and(|label| label != "PUBLIC KEY") {
            return Err(wrong());
        }
        match bytes.len() {
            POINT_BYTES if bytes[0] == 4 => Ok(bytes),
            91 if bytes.starts_with(&SPKI_PREFIX) => Ok(bytes[SPKI_PREFIX.len()..].to_vec()),
            _ if label.is_none() => private_key(written)
                .map(|pair| pair.public_key().as_ref().to_vec())
                .map_err(|_| wrong()),
            _ => Err(wrong()),
        }
    }

    fn json_object(record: &Value, what: &str) -> Result<Map<String, Json>, String> {
        let Value::Record(record) = record else {
            return Err(format!(
                "'{what}' should be a record, got {}",
                record.type_name()
            ));
        };
        record
            .borrow()
            .iter()
            .map(|(name, value)| {
                crate::http::to_json(value)
                    .map(|json| (name.to_string(), json))
                    .map_err(|error| format!("claim '{name}' cannot be put in a token: {error}"))
            })
            .collect()
    }

    pub fn sign(claims: &Value, key: &Key) -> Result<String, String> {
        let claims = json_object(claims, "claims")?;
        if !claims.get("exp").is_some_and(Json::is_number) {
            return Err(
                "a token needs an expiry, give the claims an 'exp' as a Unix time in seconds"
                    .to_string(),
            );
        }
        let mut header = Map::new();
        header.insert("alg".into(), key.algorithm.into());
        header.insert("typ".into(), "JWT".into());
        if let Some(kid) = &key.kid {
            header.insert("kid".into(), kid.as_str().into());
        }
        let signed = format!(
            "{}.{}",
            url(Json::Object(header).to_string().as_bytes()),
            url(Json::Object(claims).to_string().as_bytes())
        );
        let signature = if key.algorithm == "HS256" {
            hmac::sign(
                &hmac::Key::new(hmac::HMAC_SHA256, key.material.as_bytes()),
                signed.as_bytes(),
            )
            .as_ref()
            .to_vec()
        } else {
            private_key(&key.material)?
                .sign(&SystemRandom::new(), signed.as_bytes())
                .map_err(|_| "cannot sign the token")?
                .as_ref()
                .to_vec()
        };
        Ok(format!("{signed}.{}", url(&signature)))
    }

    fn object(part: &str) -> Option<Map<String, Json>> {
        match serde_json::from_slice(&from_url(part)?).ok()? {
            Json::Object(map) => Some(map),
            _ => None,
        }
    }

    fn time(claims: &Map<String, Json>, name: &str) -> Result<Option<f64>, String> {
        match claims.get(name) {
            None => Ok(None),
            Some(value) => value
                .as_f64()
                .map(Some)
                .ok_or_else(|| format!("the token's '{name}' is not a number")),
        }
    }

    pub fn verify(token: &str, key: &Key, now: f64) -> Result<Value, String> {
        let parts: Vec<&str> = token.split('.').collect();
        let [header, claims, signature] = parts[..] else {
            return Err(
                "the token is not a JSON Web Token, which is three base64url parts joined by dots"
                    .to_string(),
            );
        };
        let header = object(header).ok_or("the token's header is not base64url JSON")?;
        if header.get("alg").and_then(Json::as_str) != Some(key.algorithm) {
            return Err(format!(
                "the token is not signed with {}, the algorithm the key names",
                key.algorithm
            ));
        }
        if header.contains_key("crit") {
            return Err("the token's header has 'crit', which is not supported".to_string());
        }
        if let Some(kid) = &key.kid
            && header.get("kid").and_then(Json::as_str) != Some(kid)
        {
            return Err(format!("the token's kid is not the key's, '{kid}'"));
        }
        let signature = from_url(signature).ok_or("the token's signature is not base64url")?;
        let (signed, _) = token.rsplit_once('.').unwrap_or_default();
        let checked = if key.algorithm == "HS256" {
            hmac::verify(
                &hmac::Key::new(hmac::HMAC_SHA256, key.material.as_bytes()),
                signed.as_bytes(),
                &signature,
            )
            .is_ok()
        } else {
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public_key(&key.material)?)
                .verify(signed.as_bytes(), &signature)
                .is_ok()
        };
        if !checked {
            return Err("the token's signature does not match the key".to_string());
        }
        let claims = object(claims).ok_or("the token's claims are not base64url JSON")?;
        let Some(expires) = time(&claims, "exp")? else {
            return Err(
                "the token has no 'exp', and a token that never expires is refused".to_string(),
            );
        };
        if now >= expires + SKEW {
            return Err("the token has expired".to_string());
        }
        if time(&claims, "nbf")?.is_some_and(|start| now + SKEW < start) {
            return Err("the token is not valid yet, its 'nbf' is in the future".to_string());
        }
        Ok(crate::http::from_json(Json::Object(claims)))
    }

    pub fn now() -> Result<f64, String> {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_secs_f64())
            .map_err(|_| {
                "the clock reads before 1970, so a token's expiry cannot be checked".to_string()
            })
    }

    pub fn sign_native(args: &[Value]) -> Result<Value, String> {
        sign(&args[0], &key(&args[1])?).map(|token| Value::str(&token))
    }

    pub fn verify_native(args: &[Value]) -> Result<Value, String> {
        verify(text(&args[0], "Jwt.verify")?, &key(&args[1])?, now()?)
    }

    pub fn keypair_native(_: &[Value]) -> Result<Value, String> {
        let rng = SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| "cannot make an es256 key pair")?;
        let pair =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, document.as_ref(), &rng)
                .map_err(|_| "cannot make an es256 key pair")?;
        Ok(Value::record(vec![
            (Rc::from("private"), Value::str(&base64(document.as_ref()))),
            (
                Rc::from("public"),
                Value::str(&base64(pair.public_key().as_ref())),
            ),
        ]))
    }
}

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[crate::value::Value]) -> Result<crate::value::Value, String> {
    Err("Jwt is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as sign_native;
#[cfg(target_arch = "wasm32")]
use unavailable as verify_native;
#[cfg(target_arch = "wasm32")]
use unavailable as keypair_native;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
