// SPDX-License-Identifier: Apache-2.0
//! OS secret store access.
//!
//! macOS: goes through the `security` tool, the same way Claude Code stores its own login. Items
//! written this way stay readable by Claude Code without a Keychain prompt, and MinoMeter itself
//! never triggers one either.

use anyhow::{bail, Context, Result};

/// `security -i` reads each command into a 4096-byte buffer. Claude Code uses this same cut-off.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const STDIN_LINE_LIMIT: usize = 4032;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes a hex string stands for. None unless `text` is entirely hex digits, in pairs.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::io::Write;
    use std::process::{Command, Stdio};

    const SECURITY: &str = "/usr/bin/security";

    const NOT_FOUND: i32 = 44;

    fn run(args: &[&str]) -> Result<std::process::Output> {
        Command::new(SECURITY).args(args).output().context("cannot run /usr/bin/security")
    }

    pub fn get(service: &str, account: Option<&str>) -> Result<Option<String>> {
        let mut args = vec!["find-generic-password", "-s", service];
        if let Some(a) = account {
            args.extend(["-a", a]);
        }
        args.push("-w");
        let out = run(&args)?;
        if out.status.code() == Some(NOT_FOUND) {
            return Ok(None);
        }
        if !out.status.success() {
            bail!("Keychain read failed for {service}: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        let text = String::from_utf8(out.stdout).context("Keychain value is not text")?.trim_end_matches('\n').to_string();
        // `security` prints a value that has non-ASCII bytes (a name in Korean, say) as hex.
        // Everything stored here is JSON, which is never all hex digits, so hex means "decode me".
        Ok(Some(from_hex(&text).and_then(|bytes| String::from_utf8(bytes).ok()).unwrap_or(text)))
    }

    /// The account attribute of an existing item, so an update lands on the same item.
    pub fn account_of(service: &str) -> Result<Option<String>> {
        let out = run(&["find-generic-password", "-s", service])?;
        if !out.status.success() {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        Ok(text.lines().find_map(|l| l.trim().strip_prefix("\"acct\"<blob>=\"")?.strip_suffix('"').map(str::to_string)))
    }

    pub fn set(service: &str, account: &str, value: &str) -> Result<()> {
        // The value goes in through stdin, so it is not visible on a command line (other programs
        // can read command lines). This is also how Claude Code writes its own item.
        let hex = to_hex(value.as_bytes());
        let line = format!("add-generic-password -U -a \"{account}\" -s \"{service}\" -X \"{hex}\"\n");
        let quotable = |s: &str| !s.contains(['"', '\\', '\n']);
        let out = if line.len() <= STDIN_LINE_LIMIT && quotable(account) && quotable(service) {
            let mut child = Command::new(SECURITY).arg("-i").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("cannot run /usr/bin/security")?;
            // Dropping the handle closes stdin, which ends the tool's command loop.
            child.stdin.take().context("no stdin for /usr/bin/security")?.write_all(line.as_bytes())?;
            child.wait_with_output()?
        } else {
            // Too long for one stdin line (Codex logins are): the value is on the command line
            // for the moment the tool runs.
            run(&["add-generic-password", "-U", "-a", account, "-s", service, "-X", &hex])?
        };
        if !out.status.success() {
            bail!("Keychain write failed for {service}: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(())
    }

    pub fn delete(service: &str, account: &str) -> Result<()> {
        let out = run(&["delete-generic-password", "-s", service, "-a", account])?;
        if !out.status.success() && out.status.code() != Some(NOT_FOUND) {
            bail!("Keychain delete failed for {service}: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::*;

    // macOS only for now. A Windows store (Credential Manager) would go here.
    pub fn get(_service: &str, _account: Option<&str>) -> Result<Option<String>> {
        bail!("secret store is not supported on this OS yet")
    }
    pub fn account_of(_service: &str) -> Result<Option<String>> {
        bail!("secret store is not supported on this OS yet")
    }
    pub fn set(_service: &str, _account: &str, _value: &str) -> Result<()> {
        bail!("secret store is not supported on this OS yet")
    }
    pub fn delete(_service: &str, _account: &str) -> Result<()> {
        bail!("secret store is not supported on this OS yet")
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_and_rejects_non_hex() {
        let text = "{\"name\":\"한글\"}";
        assert_eq!(from_hex(&to_hex(text.as_bytes())).unwrap(), text.as_bytes());
        assert_eq!(to_hex(b"\x00\xff"), "00ff");
        for not_hex in ["", "abc", "{\"a\":1}", "zz"] {
            assert_eq!(from_hex(not_hex), None);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "writes a test item to the login Keychain; run with --ignored"]
    fn keychain_round_trip_short_non_ascii_and_long() {
        let (service, account) = ("MinoMeter-test", "round:trip@example.com");
        let long = format!("{{\"big\":\"{}\"}}", "x".repeat(5000));
        for value in ["{\"a\":\"plain\"}", "{\"name\":\"한글 이름\"}", long.as_str()] {
            set(service, account, value).unwrap();
            assert_eq!(get(service, Some(account)).unwrap().as_deref(), Some(value));
        }
        delete(service, account).unwrap();
        assert_eq!(get(service, Some(account)).unwrap(), None);
    }
}
