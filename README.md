# Ornith

An SSH client that shows how it gets to your servers: directly, through a jump
host, a proxy or a Cloudflare Tunnel. No account and no sign-up.

What it does, what is finished and what is next: [docs/PRD.md](docs/PRD.md).

## Layout

| Folder | Holds |
|---|---|
| `crates/ornith-route` | Ways to reach a server: TCP, SOCKS5, HTTP proxy, Cloudflare Tunnel |
