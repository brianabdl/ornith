// Starts the built app under tauri-driver, with its own data folder and a throwaway
// OpenSSH server on 127.0.0.1. Used by the window test and the screenshot script.
// Linux only. Your own hosts and trusted keys are never touched.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const freePort = () =>
  new Promise((r) => {
    const s = createServer().listen(0, "127.0.0.1", () => {
      const { port } = s.address();
      s.close(() => r(port));
    });
  });

/** The app built by `npm run tauri build -- --no-bundle`, unless a path is given. */
const appPath = (given) =>
  resolve(given ?? new URL("../../../target/release/ornith", import.meta.url).pathname);

/**
 * Starts sshd, writes the hosts that `hosts(server)` returns, and opens the app.
 * `server` is `{ port, key }`: the sshd port and a private key it accepts. The app
 * also gets an SSH agent that holds the key.
 * `sshdOptions` are extra lines for the sshd config.
 * `data` is a data folder to use instead of a fresh one; it is kept afterwards, so a
 * second launch can see what the first one saved.
 */
export async function launch({ app, hosts, sshdOptions = [], data = undefined }) {
  const dir = mkdtempSync(join(tmpdir(), "ornith-test-"));
  const keygen = (name) => {
    execFileSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-f", join(dir, name)]);
    return join(dir, name);
  };

  // A server that only lets in a key made for this run.
  const hostKey = keygen("host");
  const key = keygen("user");
  writeFileSync(join(dir, "allowed"), readFileSync(`${key}.pub`));
  const port = await freePort();
  writeFileSync(
    join(dir, "sshd"),
    [
      `Port ${port}`, "ListenAddress 127.0.0.1", `HostKey ${hostKey}`, `AuthorizedKeysFile ${join(dir, "allowed")}`,
      "PasswordAuthentication no", "KbdInteractiveAuthentication no", "StrictModes no", "PidFile none", "UsePAM no", "Subsystem sftp internal-sftp",
      ...sshdOptions, "",
    ].join("\n"),
  );
  const sshd = spawn("/usr/sbin/sshd", ["-D", "-e", "-f", join(dir, "sshd")], { stdio: "ignore" });

  // An SSH agent holding only that key, for hosts that sign in automatically.
  const agentSocket = join(dir, "agent");
  const agent = spawn("ssh-agent", ["-D", "-a", agentSocket], { stdio: "ignore" });
  for (let tries = 0; !existsSync(agentSocket); tries++) {
    if (tries > 50) throw new Error("ssh-agent did not start");
    await sleep(20);
  }
  execFileSync("ssh-add", ["-q", key], { env: { ...process.env, SSH_AUTH_SOCK: agentSocket }, stdio: "ignore" });

  // The app keeps its data under XDG_DATA_HOME, so it starts with only these hosts.
  data ??= join(dir, "data");
  mkdirSync(join(data, "id.my.brianabdl.ornith"), { recursive: true });
  writeFileSync(
    join(data, "id.my.brianabdl.ornith", "hosts.json"),
    JSON.stringify({ version: 1, hosts: hosts({ port, key }) }),
  );

  const driverPort = await freePort();
  const driver = spawn("tauri-driver", ["--port", String(driverPort)], {
    stdio: "ignore",
    env: { ...process.env, XDG_DATA_HOME: data, SSH_AUTH_SOCK: agentSocket },
  });
  driver.on("error", () => {
    console.error("tauri-driver was not found. Install it with: cargo install tauri-driver --locked");
    process.exit(2);
  });
  // tauri-driver always uses WebKitWebDriver's port 4445, so one run must stop its driver
  // before the next starts.
  const stop = () => {
    driver.kill();
    sshd.kill();
    agent.kill();
    rmSync(dir, { recursive: true, force: true });
  };
  process.on("exit", stop);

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
    capabilities: { alwaysMatch: { "tauri:options": { application: appPath(app) } } },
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
  const findAll = async (css) =>
    (await wd("POST", at("/elements"), { using: "css selector", value: css })).map((e) => Object.values(e)[0]);
  const find = (css) => until(async () => (await findAll(css))[0], 10_000, css);
  const click = async (css) => wd("POST", at(`/element/${await find(css)}/click`), {});
  const type = (element, text) => wd("POST", at(`/element/${element}/value`), { text });
  /** Presses the mouse on `from` and lets go `dy` pixels lower, in small steps. */
  const drag = async (from, dy) => {
    const element = { "element-6066-11e4-a52e-4f735466cecf": await find(from) };
    const steps = Array.from({ length: 10 }, (_, i) => ({ type: "pointerMove", duration: 30, origin: "pointer", x: 0, y: Math.round(dy / 10) + (i === 9 ? dy - Math.round(dy / 10) * 10 : 0) }));
    await wd("POST", at("/actions"), {
      actions: [{
        type: "pointer", id: "mouse", parameters: { pointerType: "mouse" },
        actions: [{ type: "pointerMove", duration: 0, origin: element, x: 0, y: 0 }, { type: "pointerDown", button: 0 }, ...steps, { type: "pointerUp", button: 0 }],
      }],
    });
    await wd("DELETE", at("/actions")).catch(() => {});
  };
  const screenshot = async (path) => writeFileSync(path, Buffer.from(await wd("GET", at("/screenshot")), "base64"));
  const close = async () => {
    await wd("DELETE", at("")).catch(() => {});
    process.off("exit", stop);
    const gone = new Promise((r) => driver.once("exit", r));
    stop();
    await gone;
    await sleep(300); // WebKitWebDriver lets go of its port
  };

  return { started, wd, run, until, find, findAll, click, type, drag, screenshot, close };
}
