// SPDX-License-Identifier: Apache-2.0
//! Codex CLI: login in `~/.codex/auth.json`. Usage comes from the undocumented ChatGPT backend
//! endpoint the Codex CLI itself uses. Who the login belongs to is read from its id token, offline.

use crate::{store, util, Identity, Provider, Saved, Window};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const AUTH_CLAIM: &str = "https://api.openai.com/auth";

pub struct Codex;

fn auth_path() -> Result<std::path::PathBuf> {
    Ok(store::home()?.join(".codex").join("auth.json"))
}

fn tokens(cred: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(cred).context("Codex login is not JSON")?;
    v.get("tokens").filter(|t| t.is_object()).cloned().ok_or_else(|| anyhow!("Codex is not logged in with a ChatGPT account"))
}

fn who(cred: &str) -> Result<Identity> {
    let t = tokens(cred)?;
    let claims = util::jwt_claims(t["id_token"].as_str().unwrap_or_default())?;
    let email = claims["email"].as_str().unwrap_or_default().to_string();
    let account_id = t["account_id"].as_str().or(claims[AUTH_CLAIM]["chatgpt_account_id"].as_str()).unwrap_or_default();
    if email.is_empty() && account_id.is_empty() {
        bail!("Codex login has no account information");
    }
    Ok(Identity { id: format!("codex:{account_id}:{email}"), email, plan: claims[AUTH_CLAIM]["chatgpt_plan_type"].as_str().unwrap_or_default().to_string() })
}

pub(crate) fn parse_usage(body: &Value) -> Vec<Window> {
    let mut windows = Vec::new();
    for field in ["primary_window", "secondary_window"] {
        let w = &body["rate_limit"][field];
        let Some(pct) = w["used_percent"].as_f64() else { continue };
        let (key, scope) = match w["limit_window_seconds"].as_i64() {
            Some(18000) => ("five_hour", None),
            Some(604800) => ("weekly", None),
            Some(secs) => ("other", Some(format!("{}h", secs / 3600))),
            None => ("other", None),
        };
        windows.push(Window { key: key.into(), scope, used_percent: pct, resets_at: w["reset_at"].as_i64(), window_seconds: w["limit_window_seconds"].as_i64() });
    }
    windows
}

impl Provider for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn read_live(&self) -> Result<Option<String>> {
        match std::fs::read_to_string(auth_path()?) {
            // An API-key login has no ChatGPT account to meter or switch.
            Ok(text) => Ok(Some(text).filter(|t| tokens(t).is_ok())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).context("cannot read ~/.codex/auth.json"),
        }
    }

    fn read_live_meta(&self) -> Option<Value> {
        None
    }

    fn unswitchable_live(&self) -> Result<Option<String>> {
        match std::fs::read_to_string(auth_path()?) {
            Ok(text) if !text.trim().is_empty() && tokens(&text).is_err() => Ok(Some("Codex is logged in with an API key".into())),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).context("cannot read ~/.codex/auth.json"),
        }
    }

    fn write_live(&self, saved: &Saved) -> Result<()> {
        store::write_atomic(&auth_path()?, saved.cred.as_bytes())
    }

    fn same_login(&self, a: &str, b: &str) -> bool {
        matches!((who(a), who(b)), (Ok(x), Ok(y)) if x.id == y.id)
    }

    fn identity(&self, cred: &str) -> Result<Identity> {
        who(cred)
    }

    fn usage(&self, cred: &str) -> Result<Vec<Window>> {
        let t = tokens(cred)?;
        let token = t["access_token"].as_str().ok_or_else(|| anyhow!("Codex login has no access token"))?;
        let account_id = t["account_id"].as_str().unwrap_or_default();
        let body = util::get_json(USAGE_URL, &[("Authorization", &format!("Bearer {token}")), ("chatgpt-account-id", account_id)])?;
        Ok(parse_usage(&body))
    }

    fn is_expired(&self, cred: &str) -> bool {
        let exp = tokens(cred).ok().and_then(|t| util::jwt_claims(t["access_token"].as_str()?).ok()).and_then(|c| c["exp"].as_i64());
        exp.is_some_and(|exp| exp < util::now() + 60)
    }

    fn refresh(&self, _cred: &str) -> Result<String> {
        // Not implemented yet: Codex access tokens last for days, and the CLI renews them when it runs.
        bail!("saved Codex login has expired; switch to this account once to renew it")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use serde_json::json;

    fn cred(email: &str, account_id: &str) -> String {
        let claims = json!({"email": email, AUTH_CLAIM: {"chatgpt_plan_type": "plus"}});
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims.to_string());
        json!({"tokens": {"id_token": format!("h.{payload}.s"), "access_token": "x", "account_id": account_id}}).to_string()
    }

    #[test]
    fn identity_comes_from_id_token() {
        let id = who(&cred("a@example.com", "acc1")).unwrap();
        assert_eq!((id.id.as_str(), id.email.as_str(), id.plan.as_str()), ("codex:acc1:a@example.com", "a@example.com", "plus"));
        assert!(Codex.same_login(&cred("a@example.com", "acc1"), &cred("a@example.com", "acc1")));
        assert!(!Codex.same_login(&cred("a@example.com", "acc1"), &cred("z@example.com", "acc1")));
        assert!(who(r#"{"OPENAI_API_KEY":"k","tokens":null}"#).is_err());
    }

    #[test]
    fn parses_windows_by_length() {
        let body = json!({"rate_limit": {
            "primary_window": {"used_percent": 29, "limit_window_seconds": 604800, "reset_at": 1795962983},
            "secondary_window": null}});
        let w = parse_usage(&body);
        assert_eq!(w.len(), 1);
        assert_eq!((w[0].key.as_str(), w[0].used_percent, w[0].resets_at), ("weekly", 29.0, Some(1795962983)));
        let body = json!({"rate_limit": {
            "primary_window": {"used_percent": 5, "limit_window_seconds": 18000, "reset_at": 1},
            "secondary_window": {"used_percent": 9, "limit_window_seconds": 604800, "reset_at": 2}}});
        assert_eq!(parse_usage(&body).iter().map(|w| w.key.as_str()).collect::<Vec<_>>(), ["five_hour", "weekly"]);
    }
}
