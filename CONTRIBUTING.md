# Contributing to Ornith

Thanks for helping. This page covers how to build Ornith, how to check a change,
and what a pull request needs.

## Before you start

[docs/PRD.md](docs/PRD.md) says what Ornith does, what is finished and what comes next.
For anything bigger than a fix, open an issue first so we can agree on the approach.

## Set up

You need Rust 1.95 or newer, Node 22 or newer, and the system webview.

```sh
# Debian and Ubuntu
sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev openssh-server

# Arch and CachyOS
sudo pacman -S --needed base-devel webkit2gtk-4.1 librsvg openssh
```

Windows and macOS need no extra libraries. See the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) if a build fails.

```sh
cd apps/client
npm ci
npm run tauri dev
```

## Check a change

From the repository root:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace      # starts a throwaway sshd; needs OpenSSH installed
```

In `apps/client`:

```sh
npm run build               # type checks and builds the interface
```

If you touch the terminal or the session code, also run the window test. It opens
the release build against a local OpenSSH server and checks start time, typing delay
and one million lines of output. It needs a Linux desktop session and `tauri-driver`:

```sh
cargo install tauri-driver --locked
npm run tauri build -- --no-bundle
npm run test:window
npm run test:paste
npm run test:quick
npm run test:snippets
npm run test:forwards
npm run test:files
npm run test:route
npm run test:panes
```

`test:paste` checks that several lines pasted into a production host ask first.
`test:quick` checks that an address typed in the palette connects without saving a host.
`test:snippets` checks that a saved command survives a restart and pastes without running.
`test:forwards` checks that local, remote and SOCKS forwards start with a session and carry traffic.
`test:files` checks browsing, new folders, rename, delete, upload and download in the file panel.
`test:route` checks that stops are reordered by dragging or the keyboard and tested one at a time.
`test:panes` checks two sessions side by side and find after one million lines.

The 1 GB upload from the M2 plan is slow, so it runs only when asked:

```sh
cargo test --release -p ornith-ssh --test live uploads_one_gigabyte -- --ignored --nocapture
```

`npm run screenshots` retakes the images in `docs/screenshots` the same way.

## Pull requests

- Keep each pull request to one change. Say what it changes and how you checked it.
- Add or update tests with the code. Connection code is tested against a real OpenSSH
  server, not mocks.
- Update `docs/PRD.md` in the same pull request when you change what Ornith does or
  finish a requirement, and add a line to `CHANGELOG.md`.
- Write commit messages in the imperative, with a short first line ("Ask before
  pasting into production hosts").
- CI must pass: formatting, Clippy on Linux, Windows and macOS, the tests, and the
  interface build.

## Code layout

| Folder | Holds |
|---|---|
| `crates/ornith-route` | Ways to reach a server: TCP, SOCKS5, HTTP proxy, Cloudflare Tunnel |
| `crates/ornith-ssh` | Sign-in, host key checks and shells over any route |
| `apps/client/src-tauri` | Desktop backend: saved hosts, SSH config import, sessions |
| `apps/client/src` | Interface: React, TypeScript, xterm.js |

The interface never holds a private key. Secrets stay in the Rust backend.

## License

By contributing, you agree that your work is released under the
[Apache License 2.0](LICENSE).
