# Security policy

Ornith handles SSH keys, passwords and host keys, so security reports get priority.

## Reporting a vulnerability

Please do not open a public issue. Report it privately through
[GitHub's vulnerability reporting](https://github.com/brianabdl/ornith/security/advisories/new)
instead.

Include what you found, how to reproduce it, and which version or commit you tested.
You should get an answer within 7 days. Once a fix is released, the advisory is
published with credit to you, unless you prefer otherwise.

## Supported versions

Ornith is before 1.0. Only the latest release gets security fixes.

## What Ornith promises

- Private keys, passwords, passphrases and tokens are never written to logs or files.
  Passwords and tokens stay in memory until the app quits.
- A server's host key is checked on every connection. A changed key stops the
  connection until you decide.
- `~/.ssh/config` and `~/.ssh/known_hosts` are read, never written.

A way to break any of these is a vulnerability.
