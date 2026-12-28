//! Checks Rogue ID's signed answer about who signed in (OpenID Connect Core, 3.1.3.7).

use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use serde_json::Value;

/// How far this computer's clock may be off.
const LEEWAY: i64 = 300;

fn b64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u8);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        acc = acc << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The person's number, or why the answer can't be trusted.
pub fn check(token: &str, keys: &Value, issuer: &str, client: &str, nonce: &str, now: i64) -> Result<String, String> {
    read(token, keys, issuer, client, nonce, now).map_err(|why| format!("Rogue ID's answer can't be trusted ({why}). Is this computer's clock right?"))
}

fn read(token: &str, keys: &Value, issuer: &str, client: &str, nonce: &str, now: i64) -> Result<String, &'static str> {
    let mut parts = token.split('.');
    let (Some(h), Some(p), Some(s), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return Err("form") };
    let json = |x: &str| b64(x).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let (head, claims, signature) = (json(h).ok_or("form")?, json(p).ok_or("form")?, b64(s).ok_or("form")?);
    // Only the one way of signing we expect: never what the answer itself says about it.
    if head["alg"] != "ES256" {
        return Err("way of signing");
    }
    let key = keys["keys"].as_array().into_iter().flatten().find(|k| k["kid"] == head["kid"] && k["kty"] == "EC" && k["crv"] == "P-256").ok_or("key")?;
    let part = |n: &str| key[n].as_str().and_then(b64).filter(|b| b.len() == 32).ok_or("key");
    let point = [vec![4u8], part("x")?, part("y")?].concat();
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point).verify(format!("{h}.{p}").as_bytes(), &signature).map_err(|_| "signature")?;
    if claims["iss"] != issuer {
        return Err("sender");
    }
    let for_us = claims["aud"] == client || claims["aud"].as_array().is_some_and(|a| a.len() == 1 && a[0] == client);
    if !for_us {
        return Err("receiver");
    }
    if claims["nonce"] != nonce {
        return Err("question");
    }
    let (exp, iat) = (claims["exp"].as_i64().ok_or("time")?, claims["iat"].as_i64().ok_or("time")?);
    if exp + LEEWAY < now || iat - LEEWAY > now {
        return Err("time");
    }
    claims["sub"].as_str().filter(|s| !s.is_empty()).map(str::to_string).ok_or("person")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
    use rogue_studio_chat::common::b64url;
    use serde_json::json;

    struct Signer(EcdsaKeyPair, SystemRandom);
    impl Signer {
        fn new() -> Self {
            let r = SystemRandom::new();
            let k = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &r).unwrap();
            Signer(EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, k.as_ref(), &r).unwrap(), r)
        }
        fn keys(&self) -> Value {
            let p = self.0.public_key().as_ref();
            json!({"keys": [{"kid": "other", "kty": "RSA"}, {"kid": "k1", "kty": "EC", "crv": "P-256", "x": b64url(&p[1..33]), "y": b64url(&p[33..])}]})
        }
        fn sign(&self, head: Value, claims: Value) -> String {
            let text = format!("{}.{}", b64url(head.to_string().as_bytes()), b64url(claims.to_string().as_bytes()));
            format!("{text}.{}", b64url(self.0.sign(&self.1, text.as_bytes()).unwrap().as_ref()))
        }
    }
    const NOW: i64 = 1_800_000_000;
    fn good() -> Value {
        json!({"iss": "https://id/oidc", "aud": "rogue-studio", "nonce": "n", "exp": NOW + 600, "iat": NOW, "sub": "p1"})
    }
    fn head() -> Value {
        json!({"alg": "ES256", "kid": "k1"})
    }
    fn ask(t: &str, k: &Value) -> Result<String, String> {
        check(t, k, "https://id/oidc", "rogue-studio", "n", NOW)
    }

    #[test]
    fn a_real_answer() {
        let s = Signer::new();
        assert_eq!(ask(&s.sign(head(), good()), &s.keys()).unwrap(), "p1");
        let mut list = good();
        list["aud"] = json!(["rogue-studio"]);
        assert_eq!(ask(&s.sign(head(), list), &s.keys()).unwrap(), "p1");
    }

    #[test]
    fn anything_else_is_refused() {
        let (s, other) = (Signer::new(), Signer::new());
        let with = |k: &str, v: Value| {
            let mut c = good();
            c[k] = v;
            s.sign(head(), c)
        };
        let real = s.sign(head(), good());
        let mut cut = real.split('.').map(str::to_string).collect::<Vec<_>>();
        cut[1] = b64url(json!({"iss": "https://id/oidc", "aud": "rogue-studio", "nonce": "n", "exp": NOW + 600, "iat": NOW, "sub": "somebody else"}).to_string().as_bytes());
        let bad = [
            ("signed by somebody else", other.sign(head(), good())),
            ("another person put in it", cut.join(".")),
            ("not signed", format!("{}.{}.", b64url(json!({"alg": "none"}).to_string().as_bytes()), b64url(good().to_string().as_bytes()))),
            ("another way of signing", s.sign(json!({"alg": "HS256", "kid": "k1"}), good())),
            ("a key we don't know", s.sign(json!({"alg": "ES256", "kid": "k9"}), good())),
            ("from somebody else", with("iss", json!("https://evil/oidc"))),
            ("for another product", with("aud", json!("rogue-agency"))),
            ("also for another product", with("aud", json!(["rogue-studio", "x"]))),
            ("an old question", with("nonce", json!("old"))),
            ("over", with("exp", json!(NOW - 301))),
            ("from the future", with("iat", json!(NOW + 301))),
            ("no end", with("exp", Value::Null)),
            ("nobody", with("sub", json!(""))),
            ("nonsense", "a.b".into()),
            ("nonsense", "a.b.c.d".into()),
        ];
        for (why, t) in bad {
            assert!(ask(&t, &s.keys()).is_err(), "{why}");
        }
        assert!(ask(&real, &json!({})).is_err());
    }
}
