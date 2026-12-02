//! ID-token validation: RS256 signature against the published JWKS, issuer, audience, expiry and
//! nonce. Uses `ring` (already in the tree through rustls) instead of a JWT crate.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde_json::Value;

/// The payload of a JWT without checking it (for claims of a token this program stored after
/// validating it, such as the ChatGPT account id for Codex).
pub fn unverified_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = B64.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Clock skew allowed for `exp`.
pub const LEEWAY_S: u64 = 60;

/// What the token must satisfy.
#[derive(Debug, Clone)]
pub struct Expect<'a> {
    pub issuer: &'a str,
    /// The issued client id.
    pub audience: &'a str,
    pub nonce: &'a str,
    /// Current time, Unix seconds.
    pub now: u64,
}

/// Validated identity from an ID token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdClaims {
    pub sub: String,
    pub email: Option<String>,
}

fn part(s: &str, what: &str) -> Result<Vec<u8>, String> {
    B64.decode(s.trim_end_matches('='))
        .map_err(|_| format!("ID token {what} is not base64url"))
}

fn json_part(s: &str, what: &str) -> Result<Value, String> {
    serde_json::from_slice(&part(s, what)?).map_err(|_| format!("ID token {what} is not JSON"))
}

/// Validate `token` (compact JWS) with the keys of `jwks` (`{"keys": [...]}`).
pub fn validate(token: &str, jwks: &Value, expect: &Expect<'_>) -> Result<IdClaims, String> {
    let mut it = token.split('.');
    let (Some(h), Some(p), Some(s), None) = (it.next(), it.next(), it.next(), it.next()) else {
        return Err("ID token is not a compact JWT".into());
    };
    let header = json_part(h, "header")?;
    if header["alg"] != "RS256" {
        return Err(format!("ID token algorithm {} is not RS256", header["alg"]));
    }
    let keys = jwks["keys"].as_array().cloned().unwrap_or_default();
    let kid = header["kid"].as_str();
    let key = keys
        .iter()
        .filter(|k| k["kty"] == "RSA")
        .find(|k| kid.is_none() || k["kid"].as_str() == kid)
        .ok_or("no JWKS key matches the ID token's key id")?;
    let n = part(key["n"].as_str().unwrap_or_default(), "key modulus")?;
    let e = part(key["e"].as_str().unwrap_or_default(), "key exponent")?;
    let sig = part(s, "signature")?;
    let signed = &token[..h.len() + 1 + p.len()];
    ring::signature::RsaPublicKeyComponents { n, e }
        .verify(
            &ring::signature::RSA_PKCS1_2048_8192_SHA256,
            signed.as_bytes(),
            &sig,
        )
        .map_err(|_| "ID token signature is invalid".to_string())?;

    let c = json_part(p, "payload")?;
    if c["iss"].as_str() != Some(expect.issuer) {
        return Err(format!(
            "ID token issuer {} is not {}",
            c["iss"], expect.issuer
        ));
    }
    let aud_ok = match &c["aud"] {
        Value::String(a) => a == expect.audience,
        Value::Array(a) => a.iter().any(|v| v.as_str() == Some(expect.audience)),
        _ => false,
    };
    if !aud_ok {
        return Err("ID token audience is not the issued client id".into());
    }
    let exp = c["exp"].as_u64().ok_or("ID token has no expiry")?;
    if exp + LEEWAY_S < expect.now {
        return Err("ID token has expired".into());
    }
    if c["nonce"].as_str() != Some(expect.nonce) {
        return Err("ID token nonce does not match this sign-in attempt".into());
    }
    let sub = c["sub"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("ID token has no subject")?
        .to_string();
    Ok(IdClaims {
        sub,
        email: c["email"].as_str().map(str::to_string),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scenario: The ChatGPT account id for Codex comes from the token claims.
    #[test]
    fn unverified_claims_read_the_payload() {
        let payload = B64.encode(
            serde_json::json!({"https://api.openai.com/auth": {"chatgpt_account_id": "acc-9"}})
                .to_string(),
        );
        let token = format!("e30.{payload}.sig");
        let c = unverified_claims(&token).unwrap();
        assert_eq!(
            c["https://api.openai.com/auth"]["chatgpt_account_id"],
            "acc-9"
        );
        assert!(unverified_claims("not-a-jwt").is_none());
        assert!(unverified_claims("a.!!!.c").is_none());
    }
}
