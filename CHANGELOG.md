# Changelog

All notable changes to Ornith are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-23

First preview. Linux is tested by hand; Windows and macOS builds are untested.

### Added

- Saved hosts in Production, Staging and Other groups, with search.
- Import from `~/.ssh/config`, including `ProxyJump`. The file is never changed.
- Routes through jump hosts, SOCKS5 and HTTP proxies and Cloudflare Tunnels, in any
  order.
- A route test that times each stop and names the one that fails.
- Sign-in with an SSH agent, usual keys, a chosen key or a password.
- Host key checks against Ornith's own list and `~/.ssh/known_hosts`, with a warning
  when a key changes.
- Terminal tabs with 256 colors, true color, resizing, copy and paste, and reconnect
  after a dropped connection.

[Unreleased]: https://github.com/brianabdl/ornith/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/brianabdl/ornith/releases/tag/v0.1.0
