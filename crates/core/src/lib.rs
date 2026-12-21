// SPDX-License-Identifier: Apache-2.0
//! MinoMeter core: saved accounts, switching, and usage lookups for Claude Code and Codex.
//!
//! A "live" login is the one the CLI itself reads (Keychain item or auth file). MinoMeter keeps a
//! copy of each saved account in the OS secret store and swaps a copy into the live slot to switch.
//! The live login is refreshed by the CLI, so we only read it, and re-save it before every switch.

mod claude;
mod codex;
mod lock;
mod secret;
mod store;
mod util;

pub use store::write_atomic;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

/// Usage endpoints are rate limited (the limits are not published), so lookups are spaced out (seconds).
/// The active account changes while you work; the others only change if used elsewhere.
const MIN_ACTIVE_GAP: i64 = 100;
const MIN_INACTIVE_GAP: i64 = 600;
/// Floor for an explicit refresh.
const MIN_FORCED_GAP: i64 = 20;
const RETRY_AFTER_ERROR: i64 = 120;
const RETRY_AFTER_RATE_LIMIT: i64 = 900;
/// The request never reached the provider (no network yet, for example right after waking from
/// sleep), so trying again soon costs nothing.
const RETRY_AFTER_UNREACHABLE: i64 = 10;

/// One usage limit window, for example the 5-hour or the weekly limit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// "five_hour" | "weekly" | "weekly_scoped" | "other"
    pub key: String,
    /// What the window is limited to, for example a model name. None for the overall limit.
    pub scope: Option<String>,
    pub used_percent: f64,
    /// Unix seconds.
    pub resets_at: Option<i64>,
    /// Length of the window, so a reader can tell how far into it we are.
    pub window_seconds: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct Identity {
    pub id: String,
    pub email: String,
    pub plan: String,
}

/// A saved account. Holds no secrets: the login itself lives in the OS secret store under `id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub email: String,
    pub plan: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountView {
    #[serde(flatten)]
    pub account: Account,
    pub active: bool,
    pub windows: Vec<Window>,
    /// When `windows` was fetched (Unix seconds). Older than the snapshot when a lookup was skipped or failed.
    pub fetched_at: Option<i64>,
    /// Why there are no numbers at all.
    pub error: Option<String>,
    /// Why `windows` is older than it should be: the latest lookup failed.
    pub warning: Option<String>,
}

/// A live login that is not saved yet. Switching away from it would lose it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unsaved {
    pub provider: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub accounts: Vec<AccountView>,
    pub unsaved: Vec<Unsaved>,
    pub errors: Vec<String>,
    /// Unix seconds.
    pub fetched_at: i64,
}

impl Snapshot {
    /// Whether a lookup failed because the provider could not be reached at all (no network).
    /// Worth trying again soon, unlike a failure the provider answered with.
    pub fn unreachable(&self) -> bool {
        self.accounts.iter().filter_map(|a| a.error.as_ref().or(a.warning.as_ref())).any(|why| why.contains(util::UNREACHABLE))
    }
}

/// What MinoMeter stores per account: the CLI's own login blob, plus provider side data that has
/// to be swapped together with it (Claude Code's cached account info in ~/.claude.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub cred: String,
    pub meta: Option<Value>,
}

pub(crate) trait Provider: Send + Sync {
    fn id(&self) -> &'static str;
    /// The login the CLI currently uses, exactly as the CLI stores it. None when logged out.
    fn read_live(&self) -> Result<Option<String>>;
    fn read_live_meta(&self) -> Option<Value>;
    /// Keep the CLI from changing the live login while it is read and replaced. Held for a switch.
    fn lock_live(&self) -> Result<Option<lock::DirLock>> {
        Ok(None)
    }
    fn write_live(&self, saved: &Saved) -> Result<()>;
    /// A login the CLI holds that this provider can neither save nor put back (Codex logged in
    /// with an API key). `read_live` does not report it, and switching must not overwrite it.
    fn unswitchable_live(&self) -> Result<Option<String>> {
        Ok(None)
    }
    /// Offline check that two blobs are the same login. False negatives are fine.
    fn same_login(&self, a: &str, b: &str) -> bool;
    fn identity(&self, cred: &str) -> Result<Identity>;
    fn usage(&self, cred: &str) -> Result<Vec<Window>>;
    fn is_expired(&self, cred: &str) -> bool;
    /// Get a fresh access token for a login that no CLI is using. Never call this on the live login:
    /// refresh tokens are single-use, and the CLI would be left holding a dead one.
    fn refresh(&self, cred: &str) -> Result<String>;
}

/// Last usage lookup of one account.
#[derive(Default)]
struct Cached {
    windows: Vec<Window>,
    /// 0 when no lookup has succeeded yet.
    fetched_at: i64,
    /// No automatic lookup before this time.
    retry_after: i64,
    /// No lookup at all before this time, not even an explicit refresh.
    hold_until: i64,
    last_error: Option<String>,
}

/// What a lookup yields for display.
#[derive(Debug, PartialEq)]
struct Lookup {
    windows: Vec<Window>,
    /// When `windows` was fetched. None when there are no numbers at all.
    fetched_at: Option<i64>,
    /// Why there are no numbers.
    error: Option<String>,
    /// Why `windows` is older than it should be: the latest lookup failed.
    warning: Option<String>,
}

impl Cached {
    /// Calls `fetch` only when the last good lookup is at least `gap` seconds old and the wait after
    /// a failure is over. `force` (an explicit refresh) shortens that wait, except after a rate limit.
    /// A failed lookup keeps the last good numbers and reports why as a warning; it is an error only
    /// when there are no numbers to show.
    fn lookup(&mut self, now: i64, gap: i64, force: bool, fetch: impl FnOnce() -> Result<Vec<Window>>) -> Lookup {
        let wait_until = if force { self.hold_until } else { self.retry_after };
        if now >= wait_until && now - self.fetched_at >= gap {
            match fetch() {
                Ok(windows) => *self = Cached { windows, fetched_at: now, ..Default::default() },
                Err(e) => {
                    let text = format!("{e:#}");
                    let (retry, hold) = if text.contains(util::RATE_LIMITED) {
                        (RETRY_AFTER_RATE_LIMIT, RETRY_AFTER_RATE_LIMIT)
                    } else if text.contains(util::UNREACHABLE) {
                        (RETRY_AFTER_UNREACHABLE, 0)
                    } else {
                        (RETRY_AFTER_ERROR, MIN_FORCED_GAP)
                    };
                    self.retry_after = now + retry;
                    self.hold_until = now + hold;
                    self.last_error = Some(text);
                }
            }
        }
        if self.fetched_at > 0 {
            Lookup { windows: self.windows.clone(), fetched_at: Some(self.fetched_at), error: None, warning: self.last_error.clone() }
        } else {
            Lookup { windows: Vec::new(), fetched_at: None, error: self.last_error.clone(), warning: None }
        }
    }
}

pub struct Manager {
    providers: Vec<Box<dyn Provider>>,
    store: store::Store,
    usage_cache: Mutex<HashMap<String, Cached>>,
}

impl Manager {
    pub fn new() -> Result<Self> {
        Ok(Self { providers: vec![Box::new(claude::Claude), Box::new(codex::Codex)], store: store::Store::open()?, usage_cache: Mutex::new(HashMap::new()) })
    }

    #[cfg(test)]
    fn with_parts(providers: Vec<Box<dyn Provider>>, store: store::Store) -> Self {
        Self { providers, store, usage_cache: Mutex::new(HashMap::new()) }
    }

    fn provider(&self, id: &str) -> Result<&dyn Provider> {
        self.providers.iter().map(|p| p.as_ref()).find(|p| p.id() == id).ok_or_else(|| anyhow!("unknown provider: {id}"))
    }

    /// Which saved account the live login belongs to. Checks offline first, then asks the provider.
    fn match_live(&self, p: &dyn Provider, live: &str, accounts: &[Account]) -> Result<LiveMatch> {
        for a in accounts.iter().filter(|a| a.provider == p.id()) {
            if let Some(saved) = self.store.secret(&a.id)? {
                if p.same_login(live, &saved.cred) {
                    return Ok(LiveMatch::Saved(a.id.clone()));
                }
            }
        }
        let who = p.identity(live)?;
        Ok(match accounts.iter().find(|a| a.id == who.id) {
            Some(a) => LiveMatch::Saved(a.id.clone()),
            None => LiveMatch::Unsaved(who),
        })
    }

    /// Keep the stored copy of the active account equal to the live login (the CLI rotates it).
    fn sync_active(&self, p: &dyn Provider, id: &str, live: &str) -> Result<()> {
        let current = self.store.secret(id)?;
        if current.as_ref().map(|s| s.cred.as_str()) != Some(live) {
            let meta = p.read_live_meta().or(current.and_then(|s| s.meta));
            self.store.set_secret(id, &Saved { cred: live.to_string(), meta })?;
        }
        Ok(())
    }

    /// Usage of one account, looked up at most as often as the gaps above allow.
    fn usage_cached(&self, id: &str, active: bool, force: bool, fetch: impl FnOnce() -> Result<Vec<Window>>) -> Lookup {
        let gap = if force {
            MIN_FORCED_GAP
        } else if active {
            MIN_ACTIVE_GAP
        } else {
            MIN_INACTIVE_GAP
        };
        let mut cache = self.usage_cache.lock().unwrap();
        cache.entry(id.to_string()).or_default().lookup(util::now(), gap, force, fetch)
    }

    /// Start from the usage numbers of a previous run. A restart then shows them at once instead of
    /// looking everything up again (lookups are rate limited, and a failed one would leave a blank).
    pub fn seed_usage(&self, previous: &Snapshot) {
        let mut cache = self.usage_cache.lock().unwrap();
        for a in &previous.accounts {
            if let Some(fetched_at) = a.fetched_at {
                cache.insert(a.account.id.clone(), Cached { windows: a.windows.clone(), fetched_at, ..Default::default() });
            }
        }
    }

    /// `force` is an explicit refresh by the user: it shortens the minimum gap between lookups.
    pub fn snapshot(&self, force: bool) -> Snapshot {
        let mut errors = Vec::new();
        let accounts = self.store.accounts().unwrap_or_else(|e| {
            errors.push(format!("{e:#}"));
            Vec::new()
        });
        let mut views = Vec::new();
        let mut unsaved = Vec::new();
        for p in &self.providers {
            let p = p.as_ref();
            let live = p.read_live().unwrap_or_else(|e| {
                errors.push(format!("{}: {e:#}", p.id()));
                None
            });
            let mut active_id = None;
            if let Some(live) = &live {
                match self.match_live(p, live, &accounts) {
                    Ok(LiveMatch::Saved(id)) => {
                        if let Err(e) = self.sync_active(p, &id, live) {
                            errors.push(format!("{}: {e:#}", p.id()));
                        }
                        active_id = Some(id);
                    }
                    Ok(LiveMatch::Unsaved(who)) => unsaved.push(Unsaved { provider: p.id().into(), email: who.email }),
                    Err(e) => errors.push(format!("{}: {e:#}", p.id())),
                }
            }
            for a in accounts.iter().filter(|a| a.provider == p.id()) {
                let active = active_id.as_deref() == Some(a.id.as_str());
                let usage = self.usage_cached(&a.id, active, force, || if active { p.usage(live.as_deref().unwrap_or_default()) } else { self.inactive_usage(p, &a.id) });
                let mut account = a.clone();
                account.plan = pretty_plan(&account.plan);
                views.push(AccountView { account, active, windows: usage.windows, fetched_at: usage.fetched_at, error: usage.error, warning: usage.warning });
            }
        }
        Snapshot { accounts: views, unsaved, errors, fetched_at: util::now() }
    }

    fn inactive_usage(&self, p: &dyn Provider, id: &str) -> Result<Vec<Window>> {
        let mut saved = self.store.secret(id)?.ok_or_else(|| anyhow!("saved login is missing"))?;
        if p.is_expired(&saved.cred) {
            saved.cred = p.refresh(&saved.cred)?;
            // Save at once: the old refresh token is dead now.
            self.store.set_secret(id, &saved)?;
        }
        p.usage(&saved.cred)
    }

    /// Save the live login of `provider` as an account (or update it if already saved).
    pub fn save_current(&self, provider: &str, label: Option<String>) -> Result<Account> {
        let p = self.provider(provider)?;
        let live = p.read_live()?.ok_or_else(|| anyhow!("{provider}: not logged in"))?;
        let who = p.identity(&live)?;
        let mut accounts = self.store.accounts()?;
        let label = label.filter(|l| !l.trim().is_empty());
        let account = match accounts.iter_mut().find(|a| a.id == who.id) {
            Some(a) => {
                a.email = who.email;
                a.plan = who.plan;
                if let Some(l) = label {
                    a.label = l;
                }
                a.clone()
            }
            None => {
                let label = label.unwrap_or_else(|| who.email.split('@').next().unwrap_or("account").to_string());
                let a = Account { id: who.id, provider: provider.into(), label, email: who.email, plan: who.plan };
                accounts.push(a.clone());
                a
            }
        };
        self.store.set_secret(&account.id, &Saved { cred: live, meta: p.read_live_meta() })?;
        self.store.set_accounts(&accounts)?;
        Ok(account)
    }

    /// Make `account_id` the live login. Refuses when the current live login is not saved,
    /// because overwriting it would lose that login.
    pub fn switch(&self, account_id: &str) -> Result<()> {
        let accounts = self.store.accounts()?;
        let target = accounts.iter().find(|a| a.id == account_id).ok_or_else(|| anyhow!("no such account"))?;
        let p = self.provider(&target.provider)?;
        // From reading the current login to writing the new one, the CLI must not renew it.
        let _live_lock = p.lock_live()?;
        if let Some(live) = p.read_live()? {
            match self.match_live(p, &live, &accounts).context("could not identify the current login")? {
                LiveMatch::Saved(id) if id == account_id => return Ok(()),
                LiveMatch::Saved(id) => self.sync_active(p, &id, &live)?,
                LiveMatch::Unsaved(who) => bail!("the current login ({}) is not saved yet; save it first", who.email),
            }
        } else if let Some(what) = p.unswitchable_live()? {
            bail!("{what}; switching would overwrite it, so log out of it first");
        }
        let saved = self.store.secret(account_id)?.ok_or_else(|| anyhow!("saved login is missing"))?;
        p.write_live(&saved)
    }

    pub fn rename(&self, account_id: &str, label: &str) -> Result<()> {
        let mut accounts = self.store.accounts()?;
        let a = accounts.iter_mut().find(|a| a.id == account_id).ok_or_else(|| anyhow!("no such account"))?;
        a.label = label.trim().to_string();
        self.store.set_accounts(&accounts)
    }

    /// Forget a saved account. The live login is not touched.
    pub fn remove(&self, account_id: &str) -> Result<()> {
        let mut accounts = self.store.accounts()?;
        accounts.retain(|a| a.id != account_id);
        self.store.set_accounts(&accounts)?;
        self.usage_cache.lock().unwrap().remove(account_id);
        self.store.delete_secret(account_id)
    }
}

/// Plan names as the providers show them: "prolite" -> "Pro Lite", "plus" -> "Plus".
fn pretty_plan(plan: &str) -> String {
    match plan {
        "prolite" => "Pro Lite".into(),
        p if p.chars().all(|c| c.is_ascii_lowercase()) => {
            let mut chars = p.chars();
            chars.next().map(|first| first.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default()
        }
        p => p.into(),
    }
}

enum LiveMatch {
    Saved(String),
    Unsaved(Identity),
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_000_000;

    fn window(percent: f64) -> Vec<Window> {
        vec![Window { key: "weekly".into(), scope: None, used_percent: percent, resets_at: None, window_seconds: None }]
    }

    fn fresh(percent: f64, at: i64) -> Lookup {
        Lookup { windows: window(percent), fetched_at: Some(at), error: None, warning: None }
    }

    #[test]
    fn lookup_reuses_a_fresh_value_and_refetches_an_old_one() {
        let mut c = Cached::default();
        assert_eq!(c.lookup(T0, 100, false, || Ok(window(10.0))), fresh(10.0, T0));
        // Inside the gap: the provider is not called at all.
        assert_eq!(c.lookup(T0 + 99, 100, false, || panic!("must not fetch")), fresh(10.0, T0));
        assert_eq!(c.lookup(T0 + 100, 100, false, || Ok(window(20.0))), fresh(20.0, T0 + 100));
    }

    #[test]
    fn lookup_keeps_the_last_good_value_and_says_why_it_is_old() {
        let mut c = Cached::default();
        c.lookup(T0, 100, false, || Ok(window(10.0)));
        let stale = c.lookup(T0 + 200, 100, false, || Err(anyhow!("boom")));
        assert_eq!(stale, Lookup { warning: Some("boom".into()), ..fresh(10.0, T0) });
        // It waits before trying again, then recovers and the warning clears.
        c.lookup(T0 + 200 + RETRY_AFTER_ERROR - 1, 100, false, || panic!("must wait after an error"));
        assert_eq!(c.lookup(T0 + 200 + RETRY_AFTER_ERROR, 100, false, || Ok(window(30.0))), fresh(30.0, T0 + 200 + RETRY_AFTER_ERROR));
    }

    #[test]
    fn explicit_refresh_shortens_the_wait_after_an_error() {
        let mut c = Cached::default();
        c.lookup(T0, 100, false, || Ok(window(10.0)));
        c.lookup(T0 + 200, 100, false, || Err(anyhow!("boom")));
        c.lookup(T0 + 200 + MIN_FORCED_GAP - 1, MIN_FORCED_GAP, true, || panic!("must not hammer a failing provider"));
        let at = T0 + 200 + MIN_FORCED_GAP;
        assert_eq!(c.lookup(at, MIN_FORCED_GAP, true, || Ok(window(30.0))), fresh(30.0, at));
    }

    #[test]
    fn lookup_retries_soon_when_the_provider_was_not_reached() {
        // What happens right after waking from sleep: the network is not up yet.
        let offline = || Err(anyhow!("{} https://example.test: Dns Failed", util::UNREACHABLE));
        let mut c = Cached::default();
        c.lookup(T0, 100, false, || Ok(window(10.0)));
        assert_eq!(c.lookup(T0 + 200, 100, false, offline).fetched_at, Some(T0));
        c.lookup(T0 + 200 + RETRY_AFTER_UNREACHABLE - 1, 100, false, || panic!("must wait a moment"));
        // An explicit refresh does not wait at all, and the automatic one only briefly.
        assert!(c.lookup(T0 + 201, MIN_FORCED_GAP, true, offline).warning.is_some());
        let at = T0 + 201 + RETRY_AFTER_UNREACHABLE;
        assert_eq!(c.lookup(at, 100, false, || Ok(window(30.0))), fresh(30.0, at));
    }

    #[test]
    fn lookup_waits_longer_after_a_rate_limit_and_ignores_force() {
        let mut c = Cached::default();
        let failed = c.lookup(T0, 100, false, || Err(anyhow!("{}", util::RATE_LIMITED)));
        assert_eq!(failed, Lookup { windows: Vec::new(), fetched_at: None, error: Some(util::RATE_LIMITED.into()), warning: None });
        // Even an explicit refresh (short gap) does not call the provider during the wait.
        c.lookup(T0 + RETRY_AFTER_RATE_LIMIT - 1, MIN_FORCED_GAP, true, || panic!("must wait while rate limited"));
        assert_eq!(c.lookup(T0 + RETRY_AFTER_RATE_LIMIT, MIN_FORCED_GAP, true, || Ok(window(5.0))), fresh(5.0, T0 + RETRY_AFTER_RATE_LIMIT));
    }

    #[test]
    fn plan_names_are_capitalized() {
        assert_eq!(pretty_plan("prolite"), "Pro Lite");
        assert_eq!(pretty_plan("plus"), "Plus");
        assert_eq!(pretty_plan("Ultra"), "Ultra");
        assert_eq!(pretty_plan(""), "");
    }
}

/// The account logic (save, switch, renewal of saved logins) against a fake CLI and an in-memory
/// secret store. A fake login is "<account>:<token>"; a token "old" has expired.
#[cfg(test)]
mod manager_tests {
    use super::*;
    use std::sync::Arc;

    type Shared<T> = Arc<Mutex<T>>;

    struct FakeCli {
        live: Shared<Option<String>>,
    }

    impl Provider for FakeCli {
        fn id(&self) -> &'static str {
            "fake"
        }
        fn read_live(&self) -> Result<Option<String>> {
            Ok(self.live.lock().unwrap().clone().filter(|cred| !cred.starts_with("apikey")))
        }
        fn unswitchable_live(&self) -> Result<Option<String>> {
            Ok(self.live.lock().unwrap().clone().filter(|cred| cred.starts_with("apikey")).map(|_| "the CLI is logged in with an API key".into()))
        }
        fn read_live_meta(&self) -> Option<Value> {
            None
        }
        fn write_live(&self, saved: &Saved) -> Result<()> {
            *self.live.lock().unwrap() = Some(saved.cred.clone());
            Ok(())
        }
        fn same_login(&self, a: &str, b: &str) -> bool {
            a == b
        }
        fn identity(&self, cred: &str) -> Result<Identity> {
            let account = cred.split(':').next().unwrap_or_default();
            Ok(Identity { id: format!("fake:{account}"), email: format!("{account}@example.com"), plan: "pro".into() })
        }
        fn usage(&self, cred: &str) -> Result<Vec<Window>> {
            if cred.ends_with(":old") {
                bail!("login expired or rejected");
            }
            Ok(vec![Window { key: "weekly".into(), scope: None, used_percent: 10.0, resets_at: None, window_seconds: None }])
        }
        fn is_expired(&self, cred: &str) -> bool {
            cred.ends_with(":old")
        }
        fn refresh(&self, cred: &str) -> Result<String> {
            Ok(cred.replace(":old", ":renewed"))
        }
    }

    struct MemorySecrets(Shared<HashMap<String, String>>);

    impl store::Secrets for MemorySecrets {
        fn get(&self, id: &str) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().get(id).cloned())
        }
        fn set(&self, id: &str, value: &str) -> Result<()> {
            self.0.lock().unwrap().insert(id.into(), value.into());
            Ok(())
        }
        fn delete(&self, id: &str) -> Result<()> {
            self.0.lock().unwrap().remove(id);
            Ok(())
        }
    }

    struct World {
        manager: Manager,
        live: Shared<Option<String>>,
        secrets: Shared<HashMap<String, String>>,
    }

    impl World {
        fn new(test: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("minometer-test-{}-{test}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let live = Shared::default();
            let secrets = Shared::default();
            let store = store::Store::with_secrets(dir, Box::new(MemorySecrets(Arc::clone(&secrets))));
            Self { manager: Manager::with_parts(vec![Box::new(FakeCli { live: Arc::clone(&live) })], store), live, secrets }
        }

        /// What the CLI does on login or when it renews its login.
        fn cli_writes(&self, cred: &str) {
            *self.live.lock().unwrap() = Some(cred.into());
        }

        fn log_in_and_save(&self, cred: &str) {
            self.cli_writes(cred);
            self.manager.save_current("fake", None).unwrap();
        }

        fn live(&self) -> Option<String> {
            self.live.lock().unwrap().clone()
        }

        fn saved_login(&self, id: &str) -> String {
            let raw = self.secrets.lock().unwrap().get(id).cloned().expect("no saved login");
            serde_json::from_str::<Saved>(&raw).unwrap().cred
        }
    }

    #[test]
    fn a_saved_login_shows_as_the_active_account() {
        let w = World::new("active");
        w.cli_writes("a:1");
        let before = w.manager.snapshot(false);
        assert_eq!((before.accounts.len(), before.unsaved.len()), (0, 1));
        assert_eq!(before.unsaved[0].email, "a@example.com");

        let account = w.manager.save_current("fake", None).unwrap();
        assert_eq!((account.id.as_str(), account.label.as_str()), ("fake:a", "a"));
        let after = w.manager.snapshot(false);
        assert!(after.unsaved.is_empty());
        assert!(after.accounts[0].active);
        assert_eq!((after.accounts[0].windows.len(), after.accounts[0].account.plan.as_str()), (1, "Pro"));
    }

    #[test]
    fn switching_puts_the_saved_login_live_and_marks_it_active() {
        let w = World::new("switch");
        w.log_in_and_save("a:1");
        w.log_in_and_save("b:1");
        w.manager.switch("fake:a").unwrap();
        assert_eq!(w.live().as_deref(), Some("a:1"));
        let active: Vec<_> = w.manager.snapshot(false).accounts.into_iter().filter(|a| a.active).map(|a| a.account.id).collect();
        assert_eq!(active, ["fake:a"]);
        // Switching to the account that is already live changes nothing.
        w.manager.switch("fake:a").unwrap();
        assert_eq!(w.live().as_deref(), Some("a:1"));
    }

    #[test]
    fn switching_first_saves_the_login_the_cli_has_renewed() {
        let w = World::new("renewed");
        w.log_in_and_save("a:1");
        w.log_in_and_save("b:1");
        // The CLI renewed b's login since we saved it; the saved "b:1" is dead now.
        w.cli_writes("b:2");
        w.manager.switch("fake:a").unwrap();
        assert_eq!(w.saved_login("fake:b"), "b:2");
        // So switching back brings the working login, not the dead one.
        w.manager.switch("fake:b").unwrap();
        assert_eq!(w.live().as_deref(), Some("b:2"));
    }

    #[test]
    fn an_unsaved_login_is_never_overwritten() {
        let w = World::new("unsaved");
        w.log_in_and_save("a:1");
        w.cli_writes("b:1");
        let error = w.manager.switch("fake:a").unwrap_err().to_string();
        assert!(error.contains("not saved"), "{error}");
        assert_eq!(w.live().as_deref(), Some("b:1"));
    }

    #[test]
    fn a_login_that_cannot_be_saved_is_never_overwritten() {
        let w = World::new("apikey");
        w.log_in_and_save("a:1");
        w.cli_writes("apikey-login");
        let error = w.manager.switch("fake:a").unwrap_err().to_string();
        assert!(error.contains("API key") && error.contains("log out"), "{error}");
        assert_eq!(*w.live.lock().unwrap(), Some("apikey-login".to_string()));
    }

    #[test]
    fn an_expired_saved_login_is_renewed_and_the_renewal_is_kept() {
        let w = World::new("expired");
        w.log_in_and_save("a:old");
        w.log_in_and_save("b:1");
        let snapshot = w.manager.snapshot(false);
        let a = snapshot.accounts.iter().find(|x| x.account.id == "fake:a").unwrap();
        assert_eq!((a.active, a.windows.len(), a.error.as_deref()), (false, 1, None));
        assert_eq!(w.saved_login("fake:a"), "a:renewed");
        // The live login is the CLI's to renew: it is left alone.
        assert_eq!(w.live().as_deref(), Some("b:1"));
    }

    #[test]
    fn removing_an_account_forgets_its_login_but_leaves_the_cli_alone() {
        let w = World::new("remove");
        w.log_in_and_save("a:1");
        w.manager.rename("fake:a", "  work  ").unwrap();
        assert_eq!(w.manager.snapshot(false).accounts[0].account.label, "work");
        w.manager.remove("fake:a").unwrap();
        assert!(w.secrets.lock().unwrap().is_empty());
        assert_eq!(w.live().as_deref(), Some("a:1"));
        assert!(w.manager.switch("fake:a").is_err());
    }
}
