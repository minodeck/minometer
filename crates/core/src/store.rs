// SPDX-License-Identifier: Apache-2.0
//! Saved accounts: a plain index file (no secrets) plus one secret-store item per account.

use crate::{secret, Account, Saved};
use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;

const SERVICE: &str = "MinoMeter";

/// Where the saved logins go. The app uses the OS secret store; tests use memory.
pub trait Secrets: Send + Sync {
    fn get(&self, account_id: &str) -> Result<Option<String>>;
    fn set(&self, account_id: &str, value: &str) -> Result<()>;
    fn delete(&self, account_id: &str) -> Result<()>;
}

struct OsSecrets;

impl Secrets for OsSecrets {
    fn get(&self, account_id: &str) -> Result<Option<String>> {
        secret::get(SERVICE, Some(account_id))
    }
    fn set(&self, account_id: &str, value: &str) -> Result<()> {
        secret::set(SERVICE, account_id, value)
    }
    fn delete(&self, account_id: &str) -> Result<()> {
        secret::delete(SERVICE, account_id)
    }
}

pub struct Store {
    dir: PathBuf,
    secrets: Box<dyn Secrets>,
}

/// Replace a file in one step so a crash never leaves it half written. The file is private to the user.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, bytes).with_context(|| format!("cannot write {}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))
}

pub fn home() -> Result<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).ok_or_else(|| anyhow!("no home directory"))
}

impl Store {
    pub fn open() -> Result<Self> {
        let dir = home()?.join(".minometer");
        std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        // Account names, usage and the log live here: keep the folder to this user.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(Self { dir, secrets: Box::new(OsSecrets) })
    }

    #[cfg(test)]
    pub fn with_secrets(dir: PathBuf, secrets: Box<dyn Secrets>) -> Self {
        Self { dir, secrets }
    }

    fn index(&self) -> PathBuf {
        self.dir.join("accounts.json")
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        match std::fs::read(self.index()) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("accounts.json is damaged"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e).context("cannot read accounts.json"),
        }
    }

    pub fn set_accounts(&self, accounts: &[Account]) -> Result<()> {
        write_atomic(&self.index(), &serde_json::to_vec_pretty(accounts)?)
    }

    pub fn secret(&self, account_id: &str) -> Result<Option<Saved>> {
        match self.secrets.get(account_id)? {
            Some(text) => Ok(Some(serde_json::from_str(&text).context("saved login is damaged")?)),
            None => Ok(None),
        }
    }

    pub fn set_secret(&self, account_id: &str, saved: &Saved) -> Result<()> {
        self.secrets.set(account_id, &serde_json::to_string(saved)?)
    }

    pub fn delete_secret(&self, account_id: &str) -> Result<()> {
        self.secrets.delete(account_id)
    }
}
