<div align="center">

# MinoMeter

**See how much of your Claude Code and Codex limits is left, and switch accounts in one click.**

A free macOS menu bar app by [MinoDeck](https://minodeck.com). Its core, the part that handles your logins, is open source.

[![macOS 12+](https://img.shields.io/badge/macOS-12%2B-000?style=flat-square&logo=apple)](https://minodeck.com/minometer)
[![App: free](https://img.shields.io/badge/app-free-2ea44f?style=flat-square)](https://minodeck.com/minometer)
[![Core: Apache-2.0](https://img.shields.io/badge/core-Apache--2.0-blue?style=flat-square)](LICENSE)

[**Download**](https://minodeck.com/minometer) · [What it does](#what-it-does) · [What is in this repository](#what-is-in-this-repository-and-what-is-not) · [How logins are handled](#how-the-core-handles-your-logins) · [FAQ](#faq) · [한국어](README.ko.md)

</div>

[![MinoMeter in 13 seconds: a work account near its weekly limit, an alert, then one click to switch to the personal account. Watch the video on minodeck.com](docs/images/video.en.jpg)](https://minodeck.com/minometer)

**Unofficial.** MinoMeter is not affiliated with Anthropic or OpenAI. It reads usage from endpoints that are
not publicly documented, so it may stop working for a while if a provider changes them.

## Download

**[Get MinoMeter at minodeck.com/minometer](https://minodeck.com/minometer)** (macOS 12 or later, Apple silicon and Intel).

1. Open the disk image and drag MinoMeter to Applications, then open MinoMeter. A gauge appears in the menu bar.
2. Log in to Claude Code or Codex as you usually do. The login shows up as "Unsaved login"; press **Save**.
3. Repeat for each account you use, for example `work` and `personal`.

Releases are signed with a Developer ID certificate and notarized by Apple. You can check a download yourself:

```bash
# Gatekeeper's verdict on the disk image, and on the app once it is in Applications
spctl -a -t open --context context:primary-signature -v ~/Downloads/MinoMeter.dmg
spctl -a -vv /Applications/MinoMeter.app

# Checksums: download SHA256SUMS from the same release into the same folder
cd ~/Downloads && shasum -a 256 -c SHA256SUMS --ignore-missing
```

Both `spctl` commands should answer `accepted` and `source=Notarized Developer ID`. `SHA256SUMS` is at
[minodeck.com/updates/minometer/SHA256SUMS](https://minodeck.com/updates/minometer/SHA256SUMS) and covers
the disk image, the update archive and the VS Code extension.

**VS Code extension (optional).** Download
[`MinoMeter-vscode.vsix`](https://minodeck.com/updates/minometer/MinoMeter-vscode.vsix), then run
`code --install-extension MinoMeter-vscode.vsix`. It needs the app.

**Updates.** MinoMeter checks minodeck.com once a day and shows an "Install update" button when
a new version is out. It installs nothing until you press it, and it accepts only files signed with the
MinoMeter update key. You can turn the check off in Settings.

## What it does

<img src="docs/images/switch.en.gif" width="360" alt="Switching from the work account to the personal account">

| | |
|---|---|
| **Usage at a glance** | Every saved account's weekly and per-model weekly limits, plus the 5-hour limit when a provider reports one, each with its reset time. |
| **One-click switching** | Make another saved account the active one without logging in again. Open Claude Code sessions follow. |
| **Floating widget** | Optional. Keeps the active account and its tightest limit on screen. |
| **Global shortcut** | ⌃⌘M shows or hides the status window from anywhere. |
| **Limit alerts** | A notification at 80% and at 95% of a limit. |
| **VS Code status bar** | Optional extension, attached to each release: the active account's usage in the status bar, and switching from a quick pick list. |
| **Light** | Uses under 1% of one CPU core. |
| **Private** | No analytics. Saved logins stay in the macOS Keychain, and a login is sent only to its own provider. |

The accounts in these images are samples. The images are rendered from the app's UI code, not captured from a screen.

## What is in this repository, and what is not

**MinoMeter's core is open source. The app as a whole is free, but it is not open source.**

| Part | What it is | Where | Terms |
|---|---|---|---|
| **Core** | The Rust library that reads the logins, saves and switches accounts, and asks the providers for usage | [`crates/core`](crates/core) in this repository | [Apache-2.0](LICENSE) |
| **App shell** | Menu bar icon, status window, widget, alerts, updater, the VS Code extension, and the build and release tooling | Not published | Free to use, not open source |

Why this split: the core is the only part of MinoMeter that touches your logins or talks to the providers.
It is published so that you can read exactly what happens to your logins instead of taking our word for it.
The shell around it draws what the core returns and asks it to switch; it has no code of its own that reads
a login.

The app you download is built from this core together with the shell.

## How the core handles your logins

A *live* login is the one the command line tool itself reads. MinoMeter keeps a copy of each account you save,
and switching puts one of those copies into the live slot.

**Where logins are**

| What | Where | Code |
|---|---|---|
| Claude Code's live login | Keychain item `Claude Code-credentials`, plus the cached account info (`oauthAccount`) in `~/.claude.json` | [`claude.rs`](crates/core/src/claude.rs) |
| Codex's live login | `~/.codex/auth.json` (logins with a ChatGPT account; an API-key login is not shown or saved, and a switch never overwrites it) | [`codex.rs`](crates/core/src/codex.rs) |
| Saved copies | One Keychain item per account, under the service name `MinoMeter` | [`store.rs`](crates/core/src/store.rs), [`secret.rs`](crates/core/src/secret.rs) |
| List of saved accounts | `~/.minometer/accounts.json`: id, provider, label, email and plan. No tokens. The folder is readable by your user only. | [`store.rs`](crates/core/src/store.rs) |

**What happens on a switch** (`Manager::switch` in [`lib.rs`](crates/core/src/lib.rs))

1. For Claude Code, it takes the lock Claude Code itself holds while renewing a login
   (`~/.claude/.oauth_refresh.lock`), so no session is mid-renewal. If Claude Code is busy for more than
   3 seconds, the switch stops with nothing changed.
2. It reads the live login and works out which saved account it belongs to. If the live login is not saved
   yet, the switch is refused, because overwriting it would lose that login.
3. It saves the live login again. The command line tools renew their tokens as they run, so the copy saved
   earlier may be out of date.
4. It writes the chosen account's saved login into the live slot: the Keychain item and the `oauthAccount`
   entry of `~/.claude.json` for Claude Code (under the same `~/.claude.json.lock` that Claude Code uses), or
   `~/.codex/auth.json` for Codex (replaced in one step, readable by your user only).

**Which hosts it talks to**

| Host | Request | When | What is sent | Code |
|---|---|---|---|---|
| `api.anthropic.com` | `GET /api/oauth/usage` | Looking up a Claude account's usage | That account's access token | [`claude.rs`](crates/core/src/claude.rs) |
| `api.anthropic.com` | `GET /api/oauth/profile` | Working out which account a Claude login belongs to: when you save it, or when the live login matches no saved copy | That login's access token | [`claude.rs`](crates/core/src/claude.rs) |
| `platform.claude.com` | `POST /v1/oauth/token` | Renewing a saved Claude login that is not the live one and has expired, so its usage can still be read | That login's refresh token and Claude Code's public client id | [`claude.rs`](crates/core/src/claude.rs) |
| `chatgpt.com` | `GET /backend-api/wham/usage` | Looking up a Codex account's usage | That account's access token and account id | [`codex.rs`](crates/core/src/codex.rs) |

That is the whole list. Every request goes through the two functions in [`util.rs`](crates/core/src/util.rs),
and `grep -rn "https://" crates/core/src` shows every address in the code. Two of the matches are not
requests: `https://api.openai.com/auth` is the name of a field inside a Codex login, and `https://example.test`
appears in a test.

Details worth knowing:

- **The live login is never renewed by MinoMeter.** The command line tool does that itself. Only a saved copy
  that no tool is using is renewed, and the renewed copy is stored at once.
- **Who a Codex login belongs to is read offline**, from the login's own ID token. Saved Codex logins are not
  renewed by the core; an expired one asks you to switch to that account once.
- **Keychain access goes through macOS's own `/usr/bin/security` tool** ([`secret.rs`](crates/core/src/secret.rs)).
  A login is passed to it over standard input, which other programs cannot see. A login longer than about
  2 KB does not fit that way (Codex logins are that long) and is passed as an argument for the moment the
  tool runs.
- **Every request says who it is.** The `User-Agent` is `MinoMeter/<version>` with the product page's address
  ([`util.rs`](crates/core/src/util.rs)); the core never sends another program's name.
- **Lookups are spaced out** ([`lib.rs`](crates/core/src/lib.rs)): at most one per 100 seconds for the active
  account and one per 10 minutes for the others, with a 15-minute pause after a provider answers "too many
  requests".
- The app shell adds one connection of its own: `minodeck.com`, to check for an update.

## Build and test the core

Needs Rust (stable, via [rustup](https://rustup.rs)) on macOS.

```bash
git clone https://github.com/minodeck/minometer.git
cd minometer
cargo test
```

The tests run against a stand-in command line tool and an in-memory secret store, so they neither read your
logins nor use the network. One more test writes and deletes an item named `MinoMeter-test` in your login
Keychain; it runs only when you ask for it with `cargo test -- --ignored`.

The library's entry point is `Manager`:

```rust
let manager = minometer_core::Manager::new()?;
let snapshot = manager.snapshot(false); // reads the live logins and looks up usage
for a in &snapshot.accounts {
    println!("{} ({}): {} limits, active: {}", a.account.label, a.account.provider, a.windows.len(), a.active);
}
if let Some(first) = snapshot.accounts.first() {
    manager.switch(&first.account.id)?; // make that account the live login
}
```

| File | What it holds |
|---|---|
| [`lib.rs`](crates/core/src/lib.rs) | `Manager`: snapshot, save, switch, rename, remove, and the spacing of lookups |
| [`claude.rs`](crates/core/src/claude.rs) | Claude Code: its Keychain item, `~/.claude.json`, and the usage, profile and renewal requests |
| [`codex.rs`](crates/core/src/codex.rs) | Codex: `~/.codex/auth.json` and the usage request |
| [`secret.rs`](crates/core/src/secret.rs) | Reading and writing Keychain items |
| [`store.rs`](crates/core/src/store.rs) | The saved accounts: the list file and one Keychain item per account |
| [`lock.rs`](crates/core/src/lock.rs) | The directory lock that Claude Code also uses |
| [`util.rs`](crates/core/src/util.rs) | HTTP requests, reading a token's payload, time parsing |

## FAQ

**Is this an official tool?** No. MinoMeter is unofficial and is not affiliated with Anthropic or OpenAI.

**Is the whole app open source?** No. The core in this repository is open source under Apache-2.0. The app
as a whole is free to download and use, but the shell around the core is not published.

**Where are my logins stored?** On your Mac. MinoMeter keeps a copy of the login that Claude Code or Codex
has already stored, and puts it back when you switch. The copies are in the macOS Keychain; the login in use
stays where its tool keeps it (the Keychain for Claude Code, `~/.codex/auth.json` for Codex). A login is sent
only to its own provider. No usage data is collected.

**Which limits does it show?** The weekly limit and the per-model weekly limits, plus the 5-hour limit when
a provider reports one.

**Why do the numbers sometimes lag?** Providers pause lookups that come too often. MinoMeter looks up the
active account every 2 minutes and the others every 10. If a lookup is paused, it keeps showing the last
value marked "as of N min ago" and tries again within 15 minutes.

**Does it work on Windows?** macOS only for now; a Windows version will be considered if there is demand.
An [issue](https://github.com/minodeck/minometer/issues) is the place to ask.

**Found a bug?** Open an [issue](https://github.com/minodeck/minometer/issues). Logs are in
`~/.minometer/minometer.log`; they hold no logins, but they do hold your account labels, so check before attaching.

**Found a security problem?** Please report it privately: see [SECURITY.md](SECURITY.md).

## More from MinoDeck

| | |
|---|---|
| **[MinoTabs](https://minodeck.com/minotabs)** | For Mac. Press Option+Tab for a visual grid of your Chrome tabs; in other apps the same key lists that app's windows. Handy over Screen Sharing. |
| **[MinoFind](https://minodeck.com/minofind)** | A dual-pane file manager with on-device search. On Mac now, Windows coming. |

## License, notice and trademarks

- **License.** Everything in this repository is licensed under the [Apache License 2.0](LICENSE). You may use,
  change and redistribute it, including in commercial work, under the terms of that license.
- **Notice.** If you distribute this code or something built on it, the license requires you to keep the
  [NOTICE](NOTICE) file, which credits MinoDeck, with it.
- **Trademarks.** The names "MinoMeter" and "MinoDeck" and the app icon are MinoDeck's trademarks and are not
  licensed. You may say your work is "based on MinoMeter core by MinoDeck"; a build or fork that you
  distribute needs its own name and icon. See [TRADEMARKS.md](TRADEMARKS.md).
- **The app.** The MinoMeter app is free to use. Its parts outside this repository are not open source.

Copyright 2026 MinoDeck.
