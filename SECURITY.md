# Security

MinoMeter handles the logins that Claude Code and Codex store on your Mac, so security reports are
taken seriously and handled before anything else.

The code that handles those logins is in this repository, under [`crates/core`](crates/core). Reports about
the rest of the app (the window, the widget, the updater, the VS Code extension) are welcome here too.

## Reporting a vulnerability

Please do not open a public issue for a security problem. Use one of these instead:

- **GitHub:** the "Report a vulnerability" button on this repository's
  [Security tab](https://github.com/minodeck/minometer/security/advisories/new) (private).
- **Email:** support@minodeck.com

Include what you did, what happened, the MinoMeter version (Settings shows it) and your macOS version.
Never attach a login, a token or the contents of a Keychain item. The log
(`~/.minometer/minometer.log`) holds no logins, but it does hold your account labels, so check it
before sending.

You should hear back within a week. Once a fix is released, the report is credited in the release
notes unless you prefer otherwise.

## Supported versions

Only the latest release gets fixes. The app updates itself from this repository's releases, and it
installs only files signed with the MinoMeter update key.

## What matters most

- Anything that lets another app or a web page read, copy or replace a saved login.
- Anything that sends a login anywhere other than its own provider (Anthropic or OpenAI).
- Anything that makes the app install an update that is not signed with the MinoMeter update key.
