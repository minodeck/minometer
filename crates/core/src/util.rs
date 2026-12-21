// SPDX-License-Identifier: Apache-2.0
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TIMEOUT: Duration = Duration::from_secs(10);
/// Error text for HTTP 429, also used to pick a longer retry delay.
pub const RATE_LIMITED: &str = "the provider is rate limiting usage lookups; retrying later";
/// Start of the error for a request that never got an answer (no network, DNS failure, timeout).
pub const UNREACHABLE: &str = "cannot reach";

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn check(result: std::result::Result<ureq::Response, ureq::Error>, url: &str) -> Result<Value> {
    match result {
        Ok(r) => r.into_json().with_context(|| format!("bad JSON from {url}")),
        Err(ureq::Error::Status(401, _)) | Err(ureq::Error::Status(403, _)) => bail!("login expired or rejected"),
        Err(ureq::Error::Status(429, _)) => bail!("{RATE_LIMITED}"),
        Err(ureq::Error::Status(code, _)) => bail!("HTTP {code} from {url}"),
        // The transport error already names the URL.
        Err(e) => Err(anyhow!("{UNREACHABLE} {e}")),
    }
}

/// Every request says who it is: this tool and its version, never another program's name.
pub const USER_AGENT: &str = concat!("MinoMeter/", env!("CARGO_PKG_VERSION"), " (+https://minodeck.com/minometer)");

pub fn get_json(url: &str, headers: &[(&str, &str)]) -> Result<Value> {
    let mut req = ureq::get(url).timeout(TIMEOUT).set("User-Agent", USER_AGENT);
    for (k, v) in headers {
        req = req.set(k, v);
    }
    check(req.call(), url)
}

pub fn post_json(url: &str, body: &Value) -> Result<Value> {
    check(ureq::post(url).timeout(TIMEOUT).set("User-Agent", USER_AGENT).send_json(body), url)
}

/// Payload of a JWT, without verifying the signature. Only used to read our own login's claims.
pub fn jwt_claims(token: &str) -> Result<Value> {
    let payload = token.split('.').nth(1).ok_or_else(|| anyhow!("not a JWT"))?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).context("bad JWT encoding")?;
    serde_json::from_slice(&bytes).context("bad JWT payload")
}

/// Parse an RFC 3339 time such as `2026-11-28T13:00:00.496164+00:00` to Unix seconds.
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    let num = |range: std::ops::Range<usize>| s.get(range)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let rest = s.get(19..)?;
    let zone = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone {
        "Z" | "z" => 0,
        z if z.len() == 6 => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            sign * (z.get(1..3)?.parse::<i64>().ok()? * 3600 + z.get(4..6)?.parse::<i64>().ok()? * 60)
        }
        _ => return None,
    };
    // Days from civil date (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + mi * 60 + sec - offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_with_fraction_and_offset() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339("2026-11-28T13:00:00.496164+00:00"), Some(1795870800));
        assert_eq!(parse_rfc3339("2026-11-28T22:00:00+09:00"), Some(1795870800));
        assert_eq!(parse_rfc3339("2024-02-29T00:00:00Z"), Some(1709164800));
        assert_eq!(parse_rfc3339("garbage"), None);
    }

    #[test]
    fn jwt_claims_reads_payload() {
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"email":"a@example.com","exp":5}"#);
        let claims = jwt_claims(&format!("h.{payload}.s")).unwrap();
        assert_eq!(claims["email"], "a@example.com");
        assert!(jwt_claims("nope").is_err());
    }
}
