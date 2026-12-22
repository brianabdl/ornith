// Measures the built app in a real window against a throwaway OpenSSH server:
// start time, typing delay and one million lines of output. Linux only.
//
//   npm run tauri build -- --no-bundle
//   npm run test:window [path to the built app]
//
// Needs tauri-driver (`cargo install tauri-driver --locked`), WebKitWebDriver,
// sshd and ssh-keygen. Your own hosts and trusted keys are not touched.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir, userInfo } from "node:os";
import { join, resolve } from "node:path";

/** The targets from docs/PRD.md, "How we will know it works". */
const TARGETS = { startMs: 1500, typingMs: 16, frameGapMs: 100 };
const LINES = 1_000_000;
// `seq` prints this many bytes, and the terminal turns each newline into CRLF.
const SEQ_BYTES = 6_888_896 + LINES;

const app = resolve(process.argv[2] ?? new URL("../../../target/release/ornith", import.meta.url).pathname);
const dir = mkdtempSync(join(tmpdir(), "ornith-window-"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const freePort = () =>
  new Promise((r) => {
    const s = createServer().listen(0, "127.0.0.1", () => {
      const { port } = s.address();
      s.close(() => r(port));
    });
  });

function keygen(name) {
  execFileSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-f", join(dir, name)]);
  return join(dir, name);
}

// A server that only lets in a key made for this run.
const hostKey = keygen("host");
const userKey = keygen("user");
writeFileSync(join(dir, "allowed"), readFileSync(`${userKey}.pub`));
const port = await freePort();
writeFileSync(
  join(dir, "sshd"),
  [
    `Port ${port}`, "ListenAddress 127.0.0.1", `HostKey ${hostKey}`, `AuthorizedKeysFile ${join(dir, "allowed")}`,
    "PasswordAuthentication no", "KbdInteractiveAuthentication no", "StrictModes no", "PidFile none", "UsePAM no", "",
  ].join("\n"),
);
const sshd = spawn("/usr/sbin/sshd", ["-D", "-e", "-f", join(dir, "sshd")], { stdio: "ignore" });

// The app keeps its data under XDG_DATA_HOME, so it starts with only this host.
const data = join(dir, "data");
mkdirSync(join(data, "id.my.brianabdl.ornith"), { recursive: true });
writeFileSync(
  join(data, "id.my.brianabdl.ornith", "hosts.json"),
  JSON.stringify({
    version: 1,
    hosts: [{
      id: "local", name: "local", address: "127.0.0.1", port, user: userInfo().username, group: "other",
      signIn: { type: "key", path: userKey }, route: [], onConnect: "",
    }],
  }),
);

const driverPort = await freePort();
const driver = spawn("tauri-driver", ["--port", String(driverPort)], {
  stdio: "ignore",
  env: { ...process.env, XDG_DATA_HOME: data },
});
driver.on("error", () => {
  console.error("tauri-driver was not found. Install it with: cargo install tauri-driver --locked");
  process.exit(2);
});
process.on("exit", () => {
  driver.kill();
  sshd.kill();
  rmSync(dir, { recursive: true, force: true });
});

const base = `http://127.0.0.1:${driverPort}`;
async function wd(method, path, body) {
  for (let tries = 0; ; tries++) {
    try {
      const response = await fetch(base + path, {
        method,
        headers: { "content-type": "application/json" },
        body: body && JSON.stringify(body),
      });
      const { value } = await response.json();
      if (value?.error) throw new Error(`${path}: ${value.error}: ${value.message}`);
      return value;
    } catch (e) {
      // The driver takes a moment to start listening.
      if (e.cause?.code !== "ECONNREFUSED" || tries > 50) throw e;
      await sleep(100);
    }
  }
}

const started = performance.now();
const { sessionId } = await wd("POST", "/session", {
  capabilities: { alwaysMatch: { "tauri:options": { application: app } } },
});
const at = (path) => `/session/${sessionId}${path}`;
const run = (script, ...args) => wd("POST", at("/execute/sync"), { script, args });
async function until(check, ms, what) {
  const end = performance.now() + ms;
  for (;;) {
    const value = await check();
    if (value) return value;
    if (performance.now() > end) throw new Error(`Timed out waiting for ${what}`);
    await sleep(20);
  }
}
const find = (css) =>
  until(async () => {
    const [found] = await wd("POST", at("/elements"), { using: "css selector", value: css });
    return found && Object.values(found)[0];
  }, 10_000, css);
const click = async (css) => wd("POST", at(`/element/${await find(css)}/click`), {});
const type = (element, text) => wd("POST", at(`/element/${element}/value`), { text });
const seen = (script, ms, what) => until(() => run(`const w = window.__watch; return ${script}`), ms, what);

const results = {};
let failed = false;
try {
  await find("button.host-row");
  results.startMs = Math.round(performance.now() - started);

  // From here on, note every piece of output the app receives and every frame drawn.
  // Tauri keeps its message handlers in this map. Channel messages carry an index;
  // that skips the replies to the requests that fetch them.
  await run(`
    const w = window.__watch = { bytes: 0, tail: "", frames: [], expect: "", keyAt: 0, arrivedAt: 0, shownAt: 0 };
    const handlers = window.__TAURI_INTERNALS__.callbacks;
    const add = handlers.set.bind(handlers);
    handlers.set = (id, handler) => add(id, (m) => {
      const raw = m && typeof m === "object" && "index" in m ? m.message : null;
      if (raw instanceof ArrayBuffer || Array.isArray(raw)) {
        const bytes = new Uint8Array(raw);
        w.bytes += bytes.length;
        const text = new TextDecoder().decode(bytes);
        if (w.keyAt && !w.arrivedAt && text.includes(w.expect)) {
          w.arrivedAt = performance.now();
          requestAnimationFrame(() => { w.shownAt = performance.now(); });
        }
        w.tail = (w.tail + text).slice(-4000);
      }
      return handler(m);
    });
    addEventListener("keydown", () => { if (w.expect && !w.keyAt) w.keyAt = performance.now(); }, true);
    const frame = () => { w.frames.push(performance.now()); requestAnimationFrame(frame); };
    requestAnimationFrame(frame);
  `);

  await click("button.host-row");
  await click("aside.details button.main"); // Connect
  await click("dialog button.main"); // Trust and connect
  const terminal = await find(".xterm-helper-textarea");
  await type(terminal, "echo READY$((6*6))\n");
  await seen(`w.tail.includes("READY36")`, 10_000, "the shell");
  await sleep(300);

  // Typing: from the key press to the echo arriving, and to the next frame after it.
  const delays = [];
  for (const letter of "abcdefghijklmnopqrst") {
    await run(`Object.assign(window.__watch, { expect: arguments[0], keyAt: 0, arrivedAt: 0, shownAt: 0 })`, letter);
    await type(terminal, letter);
    delays.push(await seen(`w.shownAt && [w.arrivedAt - w.keyAt, w.shownAt - w.keyAt]`, 3000, `the echo of ${letter}`));
  }
  const p95 = (i) => Math.round(delays.map((d) => d[i]).sort((a, b) => a - b)[Math.ceil(delays.length * 0.95) - 1]);
  results.typingMs = p95(0);
  results.typingToNextFrameMs = p95(1);
  await type(terminal, "\u0015"); // Ctrl+U clears the line

  // Large output: every byte arrives and the window keeps drawing frames.
  await run(`Object.assign(window.__watch, { expect: "", bytes: 0, frames: [] })`);
  const flood = performance.now();
  await type(terminal, `seq ${LINES}; echo END$((6*7))\n`);
  await seen(`w.tail.includes("END42")`, 120_000, "the end of the output");
  results.millionLinesMs = Math.round(performance.now() - flood);
  Object.assign(results, await run(`
    const w = window.__watch;
    let gap = 0;
    for (let i = 1; i < w.frames.length; i++) gap = Math.max(gap, w.frames[i] - w.frames[i - 1]);
    return { bytes: w.bytes, longestFrameGapMs: Math.round(gap), lastLineSeen: w.tail.includes("999999\\r\\n${LINES}\\r\\n") };
  `));
} catch (e) {
  console.error(e.message);
  failed = true;
} finally {
  await wd("DELETE", at("")).catch(() => {});
}

const checks = [
  ["Cold start to host list", results.startMs < TARGETS.startMs, `${results.startMs} ms`, `under ${TARGETS.startMs} ms`],
  ["Typing delay, 95th percentile", results.typingMs < TARGETS.typingMs, `${results.typingMs} ms (${results.typingToNextFrameMs} ms to the next frame)`, `under ${TARGETS.typingMs} ms`],
  [`${LINES.toLocaleString("en")} lines arrive`, results.bytes >= SEQ_BYTES && results.lastLineSeen, `${results.bytes} bytes in ${results.millionLinesMs} ms`, `at least ${SEQ_BYTES} bytes`],
  ["Longest wait between frames", results.longestFrameGapMs < TARGETS.frameGapMs, `${results.longestFrameGapMs} ms`, `under ${TARGETS.frameGapMs} ms`],
];
for (const [name, ok, got, want] of checks) {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}: ${got ?? "not measured"} (${want})`);
  failed ||= !ok;
}
process.exit(failed ? 1 : 0);
