// SPDX-License-Identifier: Apache-2.0
//! Claude Code: login in the Keychain item `Claude Code-credentials`, cached account info in
//! `~/.claude.json` (`oauthAccount`). Usage and profile come from undocumented OAuth endpoints,
//! the same ones Claude Code's own `/usage` uses.

use crate::{lock, secret, store, util, Identity, Provider, Saved, Window};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::time::Duration;

const SERVICE: &str = "Claude Code-credentials";
const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const PROFILE_URL: &str = "https://api.anthropic.com/api/oauth/profile";
const TOKEN_URL: &str = "https://platform.claude.com/v1/oauth/token";
/// Claude Code's public OAuth client id (not a secret; it is in every Claude Code install).
const CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
/// How long a switch waits for Claude Code to finish what it is doing (writing its config, or
/// renewing its login) before giving up with nothing changed.
const LOCK_WAIT: Duration = Duration::from_secs(3);
/// Claude Code holds this lock while it renews its login, with this stale threshold.
const REFRESH_LOCK: &str = ".oauth_refresh.lock";
const REFRESH_LOCK_STALE: Duration = Duration::from_secs(60);
const FIVE_HOURS: i64 = 5 * 3600;
const WEEK: i64 = 7 * 86400;
const BETA: (&str, &str) = ("anthropic-beta", "oauth-2025-04-20");

pub struct Claude;

fn oauth(cred: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(cred).context("Claude login is not JSON")?;
    v.get("claudeAiOauth").cloned().ok_or_else(|| anyhow!("Claude login has no claudeAiOauth"))
}

fn access_token(cred: &str) -> Result<String> {
    oauth(cred)?["accessToken"].as_str().map(str::to_string).ok_or_else(|| anyhow!("Claude login has no access token"))
}

fn config_path() -> Result<std::path::PathBuf> {
    Ok(store::home()?.join(".claude.json"))
}

pub(crate) fn parse_usage(body: &Value) -> Vec<Window> {
    let mut windows = Vec::new();
    for (field, key, seconds) in [("five_hour", "five_hour", FIVE_HOURS), ("seven_day", "weekly", WEEK)] {
        if let Some(pct) = body[field]["utilization"].as_f64() {
            let resets_at = body[field]["resets_at"].as_str().and_then(util::parse_rfc3339);
            windows.push(Window { key: key.into(), scope: None, used_percent: pct, resets_at, window_seconds: Some(seconds) });
        }
    }
    for limit in body["limits"].as_array().into_iter().flatten() {
        let scope = limit["scope"]["model"]["display_name"].as_str();
        if let (Some("weekly_scoped"), Some(scope), Some(pct)) = (limit["kind"].as_str(), scope, limit["percent"].as_f64()) {
            let resets_at = limit["resets_at"].as_str().and_then(util::parse_rfc3339);
            windows.push(Window { key: "weekly_scoped".into(), scope: Some(scope.into()), used_percent: pct, resets_at, window_seconds: Some(WEEK) });
        }
    }
    windows
}

impl Provider for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn read_live(&self) -> Result<Option<String>> {
        secret::get(SERVICE, None)
    }

    /// Claude Code renews its login under `~/.claude/.oauth_refresh.lock`. Holding it for a switch
    /// means no session is mid-renewal: a renewal that finished after we copied the old login
    /// would make our copy useless, or write the old account back over the new one.
    fn lock_live(&self) -> Result<Option<lock::DirLock>> {
        let dir = store::home()?.join(".claude");
        if !dir.is_dir() {
            return Ok(None);
        }
        lock::DirLock::acquire(&dir.join(REFRESH_LOCK), LOCK_WAIT, REFRESH_LOCK_STALE).map(Some).context("Claude Code is renewing its login")
    }

    fn read_live_meta(&self) -> Option<Value> {
        let bytes = std::fs::read(config_path().ok()?).ok()?;
        let config: Value = serde_json::from_slice(&bytes).ok()?;
        config.get("oauthAccount").filter(|v| v.is_object()).cloned()
    }

    fn write_live(&self, saved: &Saved) -> Result<()> {
        let account = secret::account_of(SERVICE)?.or_else(|| std::env::var("USER").ok()).ok_or_else(|| anyhow!("cannot tell the Keychain account name"))?;
        // Claude Code shows and uses the account info cached in ~/.claude.json, so it has to follow
        // the login. Every running session rewrites that file, guarded by a `<file>.lock` directory;
        // we take the same lock so neither side overwrites the other's change. It is taken before
        // anything is changed: if Claude Code is busy, the switch fails with the old login intact.
        let path = config_path()?;
        let meta = saved.meta.as_ref().filter(|_| path.exists());
        let _lock = match meta {
            Some(_) => Some(lock::DirLock::acquire(&std::path::PathBuf::from(format!("{}.lock", path.display())), LOCK_WAIT, lock::DEFAULT_STALE)?),
            None => None,
        };
        secret::set(SERVICE, &account, &saved.cred)?;
        if let Some(meta) = meta {
            let bytes = std::fs::read(&path).context("cannot read ~/.claude.json")?;
            let mut config: Value = serde_json::from_slice(&bytes).context("~/.claude.json is not valid JSON")?;
            config["oauthAccount"] = meta.clone();
            store::write_atomic(&path, &serde_json::to_vec_pretty(&config)?)?;
        }
        Ok(())
    }

    fn same_login(&self, a: &str, b: &str) -> bool {
        let token = |c: &str| oauth(c).ok().and_then(|o| o["refreshToken"].as_str().map(str::to_string));
        matches!((token(a), token(b)), (Some(x), Some(y)) if x == y)
    }

    fn identity(&self, cred: &str) -> Result<Identity> {
        let token = access_token(cred)?;
        let p = util::get_json(PROFILE_URL, &[("Authorization", &format!("Bearer {token}")), BETA])?;
        let (account, org) = (&p["account"], &p["organization"]);
        let (Some(account_id), Some(org_id)) = (account["uuid"].as_str(), org["uuid"].as_str()) else {
            bail!("unexpected profile response");
        };
        Ok(Identity {
            id: format!("claude:{account_id}:{org_id}"),
            email: account["email"].as_str().unwrap_or_default().to_string(),
            plan: org["plan_display_name"].as_str().or(org["organization_type"].as_str()).unwrap_or_default().to_string(),
        })
    }

    fn usage(&self, cred: &str) -> Result<Vec<Window>> {
        let token = access_token(cred)?;
        let body = util::get_json(USAGE_URL, &[("Authorization", &format!("Bearer {token}")), BETA])?;
        Ok(parse_usage(&body))
    }

    fn is_expired(&self, cred: &str) -> bool {
        // expiresAt is in milliseconds. Treat "about to expire" as expired.
        oauth(cred).ok().and_then(|o| o["expiresAt"].as_i64()).is_none_or(|ms| ms / 1000 < util::now() + 60)
    }

    fn refresh(&self, cred: &str) -> Result<String> {
        let mut root: Value = serde_json::from_str(cred).context("Claude login is not JSON")?;
        let refresh_token = root["claudeAiOauth"]["refreshToken"].as_str().ok_or_else(|| anyhow!("Claude login has no refresh token"))?.to_string();
        let r = util::post_json(TOKEN_URL, &json!({"grant_type": "refresh_token", "refresh_token": refresh_token, "client_id": CLIENT_ID}))
            .context("could not renew the saved Claude login")?;
        let (Some(access), Some(expires_in)) = (r["access_token"].as_str(), r["expires_in"].as_i64()) else {
            bail!("unexpected token response");
        };
        let o = &mut root["claudeAiOauth"];
        o["accessToken"] = json!(access);
        o["expiresAt"] = json!((util::now() + expires_in) * 1000);
        if let Some(new_refresh) = r["refresh_token"].as_str() {
            o["refreshToken"] = json!(new_refresh);
        }
        Ok(serde_json::to_string(&root)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_weekly_and_scoped_limits() {
        let body = json!({
            "five_hour": null,
            "seven_day": {"utilization": 32.0, "resets_at": "2026-11-28T13:00:00.496164+00:00"},
            "limits": [
                {"kind": "weekly_all", "percent": 32, "resets_at": "2026-11-28T13:00:00+00:00", "scope": null},
                {"kind": "weekly_scoped", "percent": 37, "resets_at": "2026-11-28T13:00:00+00:00",
                 "scope": {"model": {"id": null, "display_name": "Fable"}, "surface": null}}
            ]
        });
        let w = parse_usage(&body);
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].key.as_str(), w[0].used_percent, w[0].resets_at, w[0].window_seconds), ("weekly", 32.0, Some(1795870800), Some(604800)));
        assert_eq!((w[1].key.as_str(), w[1].scope.as_deref(), w[1].used_percent), ("weekly_scoped", Some("Fable"), 37.0));
    }

    #[test]
    fn parses_five_hour_when_present() {
        let body = json!({"five_hour": {"utilization": 42.5, "resets_at": "2026-11-23T08:00:00Z"}, "seven_day": null});
        let w = parse_usage(&body);
        assert_eq!(w.len(), 1);
        assert_eq!((w[0].key.as_str(), w[0].used_percent), ("five_hour", 42.5));
    }

    #[test]
    fn same_login_compares_refresh_tokens() {
        let cred = |r: &str| json!({"claudeAiOauth": {"accessToken": "a", "refreshToken": r, "expiresAt": 0}}).to_string();
        assert!(Claude.same_login(&cred("x"), &cred("x")));
        assert!(!Claude.same_login(&cred("x"), &cred("y")));
        assert!(!Claude.same_login("not json", &cred("x")));
        assert!(Claude.is_expired(&cred("x")));
    }
}
