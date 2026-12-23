# Ornith: product requirements

| | |
|---|---|
| **Owner** | Brian (brianabdl) |
| **Status** | Approved on 22 December 2026 |
| **Last updated** | 23 December 2026 |
| **Screens** | [docs/screenshots](screenshots), taken from the app by `npm run screenshots` |
| **Current milestone** | M2, Work |

This file is the single source of truth for what Ornith does, what is finished and
what comes next. It changes in the same commit as the work it describes.

**Contents:** [Summary](#1-summary) · [Users](#2-users-and-problems) ·
[Goals](#3-goals) · [Requirements](#4-requirements) · [Experience](#5-experience) ·
[Technology](#6-technology) · [Milestones and progress](#7-milestones-and-progress) ·
[How we work](#8-how-we-work) · [Risks](#9-risks) · [Decisions](#10-decisions) ·
[Open questions](#11-open-questions) · [Progress log](#12-progress-log)

## 1. Summary

Ornith is an SSH client for desktop and phone. It shows the route to every server,
whether that is a direct connection, a jump host, a proxy or a Cloudflare Tunnel, and
names the exact stop that fails. It needs no account. Later, 12 words sync an encrypted
vault between devices.

## 2. Users and problems

| User | Problem today | What Ornith does |
|---|---|---|
| Developer with a few servers | Addresses, keys and options are spread over config files and notes | Keeps hosts in one list, connects in one action |
| Self-hoster behind a home router | SSH through Cloudflare needs another tool and a config line on each device | Connects to the tunnel itself |
| Engineer behind jump hosts and proxies | "Connection timed out" does not say where | Tests each stop and names the one that failed |
| Anyone working on several devices | Sync means trusting a company with an account | Syncs data the server cannot read, without an account |

## 3. Goals

### Goals

1. Connect to any reachable server in three actions or fewer from opening the app.
2. Make routes visible, testable and easy to repair.
3. Keep keys and passwords unreadable to everyone except the user.
4. Feel fast and calm enough to replace the user's current client every day.

### Not goals

- RDP, VNC or serial connections.
- A browser version. It would send SSH traffic through a server we run.
- Generated or suggested shell commands.
- Team features before single-user sync is proven.

### How we will know it works

| Measure | Target |
|---|---|
| Owner uses Ornith instead of the previous client | 14 days in a row |
| Failed connections that name the right stop, in tests | 100% |
| Cold start to usable host list | Under 1.5 seconds on the owner's Linux machine |
| Typing delay added by Ornith | Under 16 ms at the 95th percentile |
| One million lines of output | Interface keeps responding, no lost output |
| Private keys or passwords in logs or plain files | None |

Targets are starting points. They are measured in M1 and corrected here if wrong.

## 4. Requirements

**Must** is needed for the milestone to close. **Should** can move one milestone later
with a note in [Decisions](#10-decisions).

### Hosts

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| HOST-1 | Add, edit and delete a host: name, address, port, user, group, sign-in | Must | M1 |
| HOST-2 | Group hosts as Production, Staging or Other, and search them | Must | M1 |
| HOST-3 | Import hosts from `~/.ssh/config`, including `ProxyJump`, without changing that file | Should | M1 |
| HOST-4 | Connect by typing `user@host` without saving it | Should | M2 |

### Sessions

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| SES-1 | Interactive shell with 256 colors, true color, resizing, copy and paste | Must | M1 |
| SES-2 | Several sessions in tabs | Must | M1 |
| SES-3 | Say when a connection drops, and reconnect in one action | Must | M1 |
| SES-4 | Large output never freezes the app or loses text | Must | M1 |
| SES-5 | Split panes and search in output | Should | M2 |
| SES-6 | Ask before pasting several lines into a production host | Must | M2 |

### Routes

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| ROUTE-1 | Direct connection | Must | M1 |
| ROUTE-2 | Jump hosts | Must | M1 |
| ROUTE-3 | SOCKS5 and HTTP proxies | Must | M1 |
| ROUTE-4 | Cloudflare Tunnel without `cloudflared` on this device: open, or with a service token | Must | M1 |
| ROUTE-5 | Any order of stops can be combined | Must | M1 |
| ROUTE-6 | A failure names the stop and suggests what to check | Must | M1 |
| ROUTE-7 | Visual route editor with a test for each stop | Must | M2 |
| ROUTE-8 | Cloudflare sign-in through the browser | Must | M2 |

### Sign-in and trust

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| AUTH-1 | SSH agent, key files with or without passphrase, and password | Must | M1 |
| AUTH-2 | Show the fingerprint of a new server and connect only after approval | Must | M1 |
| AUTH-3 | Block a changed host key. The safe choice is the default | Must | M1 |
| AUTH-4 | Read `~/.ssh/known_hosts`, never write to it | Must | M1 |
| AUTH-5 | Secrets stay in memory until the vault exists, never in a plain file | Must | M1 |

### Files, forwards and snippets

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| FILE-1 | Browse, upload, download, rename and delete beside the terminal | Must | M2 |
| FWD-1 | Local, remote and SOCKS forwards, listening on `127.0.0.1` by default | Must | M2 |
| SNIP-1 | Save commands, search them, and paste without running | Must | M2 |

### Vault and sync

| ID | Requirement | Priority | Milestone |
|---|---|---|---|
| VAULT-1 | Hosts and secrets encrypted on disk, key held by the system keychain | Must | M3 |
| VAULT-2 | Encrypted export and import | Must | M3 |
| SYNC-1 | Sync is optional and unlocked by 12 generated words | Must | M5 |
| SYNC-2 | Pair by QR code: single use, two minutes, approved on the existing device | Must | M5 |
| SYNC-3 | Two devices editing offline never lose a change | Must | M5 |
| SYNC-4 | Removing a device creates new words and a new vault key | Must | M5 |
| SYNC-5 | The sync server runs from one Docker Compose file | Must | M5 |

### Quality

| ID | Requirement | Priority |
|---|---|---|
| QUAL-1 | Private keys never reach the interface code | Must |
| QUAL-2 | Everything works from the keyboard, with visible focus | Must |
| QUAL-3 | Text contrast of at least 4.5:1 | Must |
| QUAL-4 | No analytics or network requests the user did not ask for | Must |
| QUAL-5 | Dependencies are checked for known security problems before a release | Must |

## 5. Experience

The approved screens decide layout, color and wording. In short: dark neutral grays,
one main action per screen, and colors that always mean the same thing.

| Color | Meaning |
|---|---|
| Blue | Live sessions and the user's own servers |
| Orange | Production, and paths through outside networks |
| Red | Failed or risky |
| Green | Passed or healthy |

The app never shows a control for something that is not built yet.

**Errors** say what happened and what to do next. Example: "No answer from db-prod on
port 22. Check that SSH is running there."

## 6. Technology

| Part | Choice |
|---|---|
| App | Tauri 2, React, TypeScript, xterm.js |
| Core | Rust, russh 0.65 or newer |
| Sync server (M5) | Fastify, Prisma, PostgreSQL, Docker |
| Platforms | Linux, Windows, macOS, then Android and iOS |

```text
Interface (React)         asks for actions, draws output, never holds a private key
      |
Core (Rust)
  ornith-ssh               sign-in, host keys, shells
  ornith-route             TCP, SOCKS5, HTTP proxy, Cloudflare Tunnel
      |
Optional stops            Cloudflare, proxy, jump host
      |
The user's server
```

## 7. Milestones and progress

Status is one of **Done**, **In progress**, **Not started** or **Blocked**. An item is
Done only when its check passes and the work is on `main`.

| Milestone | Outcome | Status |
|---|---|---|
| M1 Connect | Reach a real server from the app, over any route | Done |
| M2 Work | Route editor, files, forwards and snippets | In progress |
| M3 Protect | Encrypted vault and export | Not started |
| M4 Release | Signed desktop installers with updates | Not started |
| M5 Sync | 12 words, pairing and the sync server | Not started |
| M6 Phones | Android, then iOS | Not started |

### M1 Connect

| Work | Covers | Status | Done when |
|---|---|---|---|
| Product requirements | | Done | The owner approves this document |
| Route library | ROUTE-1, 3, 4 | Done | Each kind of stop carries a real SSH session in tests |
| SSH core | ROUTE-2, 5, 6; AUTH-1 to 4 | Done | Tests pass against a real OpenSSH server, including refused and changed keys |
| Desktop shell | SES-4, AUTH-5 | Done | The app opens on the owner's Linux machine and one million lines stay smooth |
| Hosts screen | HOST-1 to 3 | Done | Hosts survive a restart, import matches `~/.ssh/config` |
| Session screen | SES-1 to 3 | Done | `vim`, `top` and `tmux` work, and a dropped connection can be reopened |
| Real tunnel check | ROUTE-4 | Done | The owner connects through his own Cloudflare Tunnel |

**Known now**

- The app runs on the owner's CachyOS machine and on Ubuntu. It has not run on Windows
  or macOS yet.
- A real Cloudflare Tunnel works without `cloudflared`: sign-in in 0.9 to 1.1 s once the
  tunnel is warm, against 2.5 to 3.6 s for OpenSSH through `cloudflared`. The first
  connection of the day took 5.3 s. Automated tests still use a local stand-in.
- `npm run test:window` measures the built app on the owner's machine against a local
  OpenSSH server: start 0.46 to 0.70 s, typing delay 3 to 4 ms, one million lines in
  1.3 to 1.4 s, longest frame gap 35 to 89 ms. The higher figures came while the
  desktop was indexing files. A typed letter reaches the screen at the next frame, up to
  16 ms later; that wait is the display's, not Ornith's.
- With `WEBKIT_DISABLE_COMPOSITING_MODE=1` set, the last output can appear late. Do not
  set it.

### M2 Work

M2 closes when the owner stops needing another SSH or file transfer app. The work is
ordered so that each step is usable on its own: the safety fix first, then daily
helpers, then larger features, and last the work that needs outside setup.

| Work | Covers | Status | Done when |
|---|---|---|---|
| Paste guard | SES-6 | Done | Pasting two or more lines into a Production host asks first; Other hosts paste at once |
| Quick connect | HOST-4 | Done | Typing `user@host` in the palette connects, and nothing is saved unless asked |
| Snippets | SNIP-1 | Done | Saved commands survive a restart, are found by search and paste without Enter |
| Port forwards | FWD-1 | Done | Local, remote and SOCKS forwards carry traffic in tests against OpenSSH, and listen on `127.0.0.1` unless changed |
| Files | FILE-1 | Done | Browse, upload, download, rename and delete work over every kind of route in tests, and a 1 GB upload completes |
| Route editor | ROUTE-7 | Done | A route is built by dragging stops, and each stop can be tested on its own |
| Cloudflare browser sign-in | ROUTE-8 | Waiting on owner | The owner reaches a host behind Cloudflare Access after signing in through the browser, with no service token |
| Split panes and search | SES-5 | Done | Two panes in one tab work side by side, and search finds text in one million lines |

**Known now**

- Files use SFTP through `russh-sftp` 4.0 (Apache-2.0). Before adding it: last change
  8 Dec 2026, not archived, no published security advisories. File pickers come from
  the official Tauri dialog plugin.
- Browser sign-in needs a host behind Cloudflare Access. The owner's tunnel has no
  Access policy yet; one has to be added before that item can be built and checked.
  It is not built against a stand-in, because the stand-in would only repeat our
  guesses about a service that publishes no spec.
- How `cloudflared` signs in, read from its source (Apache-2.0): a `HEAD` request with
  a metadata header returns a signed JWT naming the Access application, checked
  against the account's public keys; the browser opens `/cdn-cgi/access/cli` with a
  NaCl box public key; the app polls `login.cloudflareaccess.org/transfer/<key>`,
  decrypts the reply and sends the token in a `Cf-Access-Token` header.
- The route editor keeps the saved format, so routes saved before it open unchanged.

### M3 to M6

These get the same breakdown when the milestone before them is close to finished, so
the plan uses what we learned. Until then the requirements above define their scope.

| Milestone | Closes when |
|---|---|
| M3 Protect | No secret is readable on disk, checked by searching the app's files |
| M4 Release | Clean install and update succeed on Linux, Windows and macOS |
| M5 Sync | Two devices edit offline and keep every change; an outside review of the encryption is done |
| M6 Phones | Returning to the app reconnects without retyping anything |

## 8. How we work

### Commits

- One commit is one working change that can be undone alone.
- The message describes the change, such as "Reject changed host keys". It never
  carries milestone or step numbers.
- Messages name no tools and no co-authors.
- `main` always builds and passes its tests. Unfinished work stays on a branch.
- A commit that finishes or changes planned work also updates this file.

### Checkpoints and going back

A tag marks each state worth returning to, named after what works, such as
`checkpoint/ssh-core`. The [progress log](#12-progress-log) lists them.

| Situation | What we do |
|---|---|
| One change is wrong | `git revert <commit>` undoes it and keeps the rest |
| Several related changes are wrong | Revert them together, newest first |
| A whole direction is wrong | Start a branch from the last good tag and compare before replacing `main` |

History on `main` is never rewritten. After going back, the item returns to
In progress and the log says why.

### Definition of done

1. The check in the milestone table passes.
2. New behavior has a test, or a written manual check when it cannot be automated.
3. Errors on the path tell the user what to do.
4. This file is up to date.

## 9. Risks

| Risk | Effect | Response |
|---|---|---|
| Cloudflare changes how its client connects. It has no published specification for other clients | Tunnels stop working | Check against a real tunnel in M1; keep an installed `cloudflared` as the desktop fallback |
| The Linux webview draws large output slowly | The terminal feels worse than the current one | Measure in M1 before building more screens; Electron with the same core is the fallback |
| Security problems in dependencies | Servers or keys exposed | Follow russh releases; check dependencies before each release |
| Mistakes in our own encryption design | Vault readable by others | Standard building blocks only; outside review before public sync |
| Scope grows | Nothing ships | New ideas go to open questions, not into the current milestone |

## 10. Decisions

| Date | Decision | Why |
|---|---|---|
| 22 Dec 2026 | No accounts, email or passwords | Nothing personal to store or leak |
| 22 Dec 2026 | Sync uses 12 generated words, starting in M5 | The app is useful before a server exists |
| 22 Dec 2026 | Dark neutral theme first, light theme before release | Owner's choice after comparing versions |
| 22 Dec 2026 | Route library, SSH core and interface stay separate | Each can be replaced or rolled back alone |
| 23 Dec 2026 | The code is public under the Apache License 2.0 | Owner's choice; permissive, with a patent grant |
| 23 Dec 2026 | Preview installers for Linux, Windows and macOS are built by CI from version tags, unsigned until M4 | People can try Ornith before signing is set up |
| 22 Dec 2026 | The name is Ornith | Owner's choice; it matches the project folder |
| 22 Dec 2026 | Progress is tracked here, not in commit messages | Keeps the history technical and readable |

## 11. Open questions

| Question | Needed by |
|---|---|
| Who pays for hosted sync? | M5 |

## 12. Progress log

Newest first. Each entry says what changed and how it was checked.

| Date | Change | Checked by | Checkpoint |
|---|---|---|---|
| 23 Dec 2026 | Split panes and find: Ctrl+Shift+D or the Split button opens a second session to the same host beside the first, and snippets go to the pane last typed in. Ctrl+Shift+F finds text in a session's output; Enter and Shift+Enter step through matches. Find covers the 10,000 lines a session keeps | `npm run test:panes` in the built app: panes side by side with their own shells; after `seq 1 1000000` find shows the last line and finds `999999` in about 100 ms; Escape closes find; a pane that exits leaves the other. All other app tests still pass | |
| 23 Dec 2026 | Route editor: the host form shows the route in order, stops are reordered by dragging a handle or with the arrow keys on it, and each stop has a test that reaches every stop up to it, as the form stands, without signing in to the server. A new host key or a missing secret is asked for in place | A test against OpenSSH reaches part of a three-stop route and names a dead proxy; `npm run test:route` in the built app: saved route opens unchanged, drag and keyboard reorder, first stop tested alone, jump host signed in after trusting its key, edits clear old results, a dead proxy fails at its stop | |
| 23 Dec 2026 | Files: a panel beside the terminal browses the server over SFTP on the session's connection, makes folders, renames without replacing, deletes after asking (Cancel first) and uploads or downloads with progress. Transfers write to a temporary name and rename when complete | Tests against OpenSSH, directly and through a SOCKS proxy, a tunnel and a jump host: 3 MB both ways intact, rename, recursive delete; 1 GiB uploaded in 2.3 s (471 MB/s); `npm run test:files` in the built app passes 9 checks. The system file pickers are not driven by the test | |
| 23 Dec 2026 | Port forwards: local, remote and SOCKS5 forwards are saved on a host, start with each session and stop when it closes. They listen on `127.0.0.1` unless changed, and the host form warns when they do not. A port that is taken is shown in the route bar; the shell still opens | 4 tests against OpenSSH (local with 4 MB both ways, remote, SOCKS by name and refused, taken port); `npm run test:forwards` in the built app: all three carry traffic and stop with the session | |
| 23 Dec 2026 | Snippets: saved commands are kept in `snippets.json`, edited in a Snippets dialog and pasted from the palette into the session in front. A trailing line break is dropped and pasting goes through the paste guard | `npm run test:snippets` across two starts of the built app: saved, found by search after the restart, not run on paste, run after Enter; a store test covers duplicates and empty snippets | |
| 23 Dec 2026 | Quick connect: typing `[user@]host[:port]` in the palette offers to connect once or to save it as a host. An unsaved host signs in automatically and is never written to the host list | `npm run test:quick` in the built app: Enter connects and the shell works, the tab is named after the address, the host list is unchanged, and Save opens the host form filled in; the paste and window tests still pass | |
| 23 Dec 2026 | Paste guard: several lines pasted into a Production host, by keyboard, middle click or the context menu, show the lines and ask first; Cancel is the default | `npm run test:paste` in the built app: one line pastes at once, Cancel pastes nothing, Paste runs every line, Other hosts paste without asking; `npm run test:window` still passes | |
| 23 Dec 2026 | M1 done: the owner connected to his server through his Cloudflare Tunnel from the app | Used by hand: the route bar showed Cloudflare 522 ms and the server 647 ms, and the shell worked | `checkpoint/m1-connect` |
| 23 Dec 2026 | Real Cloudflare Tunnel check: the route library reached the owner's server through his tunnel, without `cloudflared` and without an Access token | A program using the app's connection code signed in with the SSH agent, opened a shell and ran commands in it; the host key matched `~/.ssh/known_hosts` and the key OpenSSH saw through `cloudflared` | |
| 23 Dec 2026 | Public repository: license, CI on Linux, Windows and macOS, release builds from tags, screenshots, contribution and security guides | `.deb`, `.rpm` and AppImage built and started on the owner's machine; CI results on GitHub | |
| 23 Dec 2026 | Fixed: one million lines froze the window for up to 120 ms at the start, because output went out in hundreds of tiny pieces. While the window is busy drawing, output now waits to be sent in larger pieces | `npm run test:window`: longest frame gap 35 to 46 ms, was 94 to 126 ms; typing delay unchanged at 3 ms | |
| 23 Dec 2026 | Window test: start time, typing delay and one million lines, measured in the built app | Passes 2 runs in a row on the owner's machine | |
| 22 Dec 2026 | Fixed: Enter on the changed host key warning replaced the trusted key. The safe button now has focus | Repeated in the app; the stored key did not change | `checkpoint/first-connection` |
| 22 Dec 2026 | Fixed: search put hosts that pass through a match above the match itself | Repeated in the app | `checkpoint/first-connection` |
| 22 Dec 2026 | Desktop app: hosts, SSH config import, route test, tabs, terminal, reconnect | Used by hand against OpenSSH: jump host, `vim`, `tmux`, paste, resize, dropped connection, restart; 1 million lines in 2.1 s | `checkpoint/first-connection` |
| 22 Dec 2026 | SSH core: sign-in, host key checks, shells and combined routes | 19 tests with OpenSSH and a small password server; 1 million lines through a tunnel arrive intact | `checkpoint/ssh-core` |
| 22 Dec 2026 | Product requirements approved, name settled as Ornith | Owner | |
| 22 Dec 2026 | Route library: TCP, SOCKS5, HTTP proxy, Cloudflare Tunnel | 3 HTTP proxy tests; others await the SSH core | |
