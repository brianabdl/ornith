# Ornith

An SSH client that shows how it gets to your servers: directly, through a jump
host, a proxy or a Cloudflare Tunnel. No account and no sign-up.

What it does, what is finished and what is next: [docs/PRD.md](docs/PRD.md).

## Layout

| Folder | Holds |
|---|---|
| `crates/ornith-route` | Ways to reach a server: TCP, SOCKS5, HTTP proxy, Cloudflare Tunnel |
| `crates/ornith-ssh` | Sign-in, host key checks and shells over any route |
| `apps/client` | Desktop app: React interface and Tauri backend |

## Run it

Needs Rust 1.95 or newer, Node 22 or newer, and on Linux the system webview.

```sh
# Arch and CachyOS
sudo pacman -S --needed base-devel webkit2gtk-4.1 librsvg

cd apps/client
npm ci
npm run tauri dev
```

The first start compiles everything and takes a few minutes. For an installable build,
run `npm run tauri build`.

Ornith keeps your hosts and trusted keys in its own data folder. It reads
`~/.ssh/config` and `~/.ssh/known_hosts` and never writes to them. Passwords,
passphrases and tokens stay in memory until you quit.

## Tests

`cargo test --workspace` needs `sshd`, `ssh-keygen` and `ssh-agent` installed.

`npm run test:window` in `apps/client` opens the built app against a throwaway
OpenSSH server and checks start time, typing delay and one million lines of output.
It needs a desktop session, `WebKitWebDriver` and `tauri-driver`:

```sh
cargo install tauri-driver --locked
npm run tauri build -- --no-bundle
npm run test:window
```
