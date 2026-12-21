// SPDX-License-Identifier: Apache-2.0
//! A directory lock compatible with the `proper-lockfile` npm package, which Claude Code uses to
//! guard `~/.claude.json`: the lock is a directory named `<file>.lock`, created with mkdir (which
//! is atomic). A lock whose modification time is older than the stale threshold was left behind
//! by a dead process and may be taken over. Long holders keep refreshing that time; we hold the
//! lock for milliseconds, so we do not need to.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// proper-lockfile's default stale threshold. Callers pass their lock's own value.
pub const DEFAULT_STALE: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(25);

/// Held until dropped.
pub struct DirLock {
    path: PathBuf,
}

impl DirLock {
    /// Take the lock at `path`, waiting up to `wait` for another holder to release it.
    /// A lock not touched for `stale` is taken over.
    pub fn acquire(path: &Path, wait: Duration, stale: Duration) -> Result<Self> {
        let deadline = Instant::now() + wait;
        loop {
            match std::fs::create_dir(path) {
                Ok(()) => return Ok(Self { path: path.to_path_buf() }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if is_stale(path, stale) && std::fs::remove_dir(path).is_ok() {
                        continue;
                    }
                }
                Err(e) => return Err(e).with_context(|| format!("cannot create lock {}", path.display())),
            }
            if Instant::now() >= deadline {
                bail!("{} is held by another program; try again in a moment", path.display());
            }
            std::thread::sleep(POLL);
        }
    }
}

impl Drop for DirLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.path);
    }
}

fn is_stale(path: &Path, stale: Duration) -> bool {
    let modified = std::fs::metadata(path).and_then(|m| m.modified());
    modified.is_ok_and(|m| SystemTime::now().duration_since(m).is_ok_and(|age| age > stale))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STALE: Duration = DEFAULT_STALE;

    fn temp_lock(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("minometer-test-{}-{name}.lock", std::process::id()));
        let _ = std::fs::remove_dir(&path);
        path
    }

    #[test]
    fn lock_exists_while_held_and_is_removed_on_drop() {
        let path = temp_lock("held");
        let lock = DirLock::acquire(&path, Duration::ZERO, STALE).unwrap();
        assert!(path.is_dir());
        drop(lock);
        assert!(!path.exists());
    }

    #[test]
    fn second_taker_waits_then_fails_and_succeeds_after_release() {
        let path = temp_lock("contended");
        let first = DirLock::acquire(&path, Duration::ZERO, STALE).unwrap();
        assert!(DirLock::acquire(&path, Duration::from_millis(60), STALE).is_err());
        drop(first);
        assert!(DirLock::acquire(&path, Duration::ZERO, STALE).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_stale_lock_is_taken_over_but_a_fresh_one_is_not() {
        let path = temp_lock("stale");
        std::fs::create_dir(&path).unwrap();
        assert!(DirLock::acquire(&path, Duration::ZERO, STALE).is_err(), "a fresh foreign lock must be respected");
        let old = SystemTime::now() - STALE - Duration::from_secs(5);
        std::fs::File::open(&path).unwrap().set_modified(old).unwrap();
        assert!(DirLock::acquire(&path, Duration::ZERO, STALE).is_ok());
    }
}
