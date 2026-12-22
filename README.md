# Ornith

[![CI](https://github.com/brianabdl/ornith/actions/workflows/ci.yml/badge.svg)](https://github.com/brianabdl/ornith/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/brianabdl/ornith?include_prereleases&sort=semver)](https://github.com/brianabdl/ornith/releases)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

An SSH client that shows how it reaches each server: directly, through a jump host, a
SOCKS5 or HTTP proxy, or a Cloudflare Tunnel. When a connection fails, Ornith names
the stop that failed. No account and no sign-up.

![Hosts grouped by environment, each with its route and connection time](docs/screenshots/hosts.png)

## Features

- Keeps hosts in one list, grouped as Production, Staging or Other, with search.
- Imports hosts from `~/.ssh/config`, including `ProxyJump`, and never changes the file.
- Combines jump hosts, SOCKS5 and HTTP proxies and Cloudflare Tunnels in any order.
  Cloudflare Tunnels need no `cloudflared`, and Access service tokens are supported.
- Tests a route stop by stop, times each one and says which one failed and why.
- Signs in with your SSH agent, your usual keys, a chosen key or a password.
- Checks host keys against its own list and `~/.ssh/known_hosts`, and stops when a key
  changes.
- Opens sessions in tabs with 256 colors, true color, copy and paste, and reconnect.

| A route that fails | A session through a jump host |
|---|---|
| ![The route test names the stop that failed and suggests what to check](docs/screenshots/failed-route.png) | ![A terminal session with the route shown underneath](docs/screenshots/session.png) |

## Install

Download the installer for your system from
[Releases](https://github.com/brianabdl/ornith/releases):

| System | File |
|---|---|
| Debian, Ubuntu | `.deb` |
| Fedora, openSUSE | `.rpm` |
| Other Linux | `.AppImage` |
| Windows 10 and 11 | `-setup.exe` |
| macOS | `.dmg` (`aarch64` for Apple silicon, `x64` for Intel) |

Ornith is an early preview. Linux is used daily. The Windows and macOS builds have not
been tried by hand yet, and Cloudflare Tunnel support has so far been tested only
against a local stand-in.

The installers are not signed yet. On Windows, SmartScreen may warn on the first start:
choose More info, then Run anyway. On macOS, right-click Ornith in Applications and
choose Open the first time.

## Build from source

You need Rust 1.95 or newer, Node 22 or newer, and on Linux the system webview:

```sh
# Debian and Ubuntu
sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev

# Arch and CachyOS
sudo pacman -S --needed base-devel webkit2gtk-4.1 librsvg
```

Then:

```sh
cd apps/client
npm ci
npm run tauri dev      # run from source
npm run tauri build    # build installers into target/release/bundle
```

The first build compiles everything and takes a few minutes. Tests and checks are
described in [CONTRIBUTING.md](CONTRIBUTING.md).

## Privacy and security

Ornith keeps your hosts and trusted keys in its own data folder. It reads
`~/.ssh/config` and `~/.ssh/known_hosts` but never writes to them. Passwords,
passphrases and tokens stay in memory until you quit. Ornith has no telemetry and
connects only to the stops on your routes.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Project layout

| Folder | Holds |
|---|---|
| `crates/ornith-route` | Ways to reach a server: TCP, SOCKS5, HTTP proxy, Cloudflare Tunnel |
| `crates/ornith-ssh` | Sign-in, host key checks and shells over any route |
| `apps/client` | Desktop app: React and xterm.js interface, Tauri 2 backend |
| `docs/PRD.md` | Requirements, milestones and progress |

## Roadmap

| Milestone | Outcome |
|---|---|
| M1 Connect | Reach a real server over any route (in progress) |
| M2 Work | Route editor, files, port forwards and snippets |
| M3 Protect | Encrypted vault and export |
| M4 Release | Signed desktop installers with updates |
| M5 Sync | Sync between devices with 12 generated words, no account |
| M6 Phones | Android, then iOS |

Details are in [docs/PRD.md](docs/PRD.md).

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains
how to build, test and send a change.

## License

[Apache License 2.0](LICENSE)
