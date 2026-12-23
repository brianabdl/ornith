// Checks the file panel in the built app against a throwaway OpenSSH server: browse,
// make a folder, rename, delete, upload and download. WebDriver cannot drive the
// system file pickers, so uploads and downloads call the commands the panel calls once
// a file is picked, with the panel's own session.
// Linux only. Same requirements as window.mjs:
//
//   npm run tauri build -- --no-bundle
//   npm run test:files [path to the built app]
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launch } from "./harness.mjs";

const root = mkdtempSync(join(tmpdir(), "ornith-files-"));
const there = join(root, "server");
const here = join(root, "here");
mkdirSync(join(there, "logs"), { recursive: true });
mkdirSync(here);
writeFileSync(join(there, "notes.txt"), "hello");
const payload = Buffer.alloc(20_000_000);
for (let i = 0; i < payload.length; i++) payload[i] = (i * 7) % 251;
writeFileSync(join(here, "upload.bin"), payload);

const { find, click, type, until, run, close } = await launch({
  app: process.argv[2],
  hosts: ({ port, key }) => [{
    id: "h", name: "h", address: "127.0.0.1", port, user: "", group: "production",
    signIn: { type: "key", path: key }, route: [], onConnect: "", forwards: [],
  }],
});

const results = [];
const check = (name, ok) => results.push([name, ok]);
const names = () => run(`return [...document.querySelectorAll(".files-list .file-name")].map((n) => n.textContent)`);
const pick = (name) => run(`[...document.querySelectorAll(".file-row")].find((r) => r.querySelector(".file-name").textContent === arguments[0])?.click()`, name);
const listed = (want) => until(async () => { const n = await names(); return JSON.stringify(n) === JSON.stringify(want) && n; }, 10_000, `the list ${want}`);
const transfers = () => run(`return [...document.querySelectorAll(".transfers li")].map((t) => t.textContent)`);
/** Calls a transfer command as the panel does, with a progress channel. Returns the number of progress reports. */
const transfer = (command, args) => run(`
  const internals = window.__TAURI_INTERNALS__;
  const reports = [];
  // Channel messages arrive as { message, index }, possibly after the command returns.
  const progress = "__CHANNEL__:" + internals.transformCallback((m) => "done" in (m.message ?? m) && reports.push(m.message ?? m));
  const session = document.querySelector(".files").dataset.session;
  return internals.invoke(arguments[0], { ...arguments[1], session, progress })
    .then(() => new Promise((done) => setTimeout(() => done(reports), 300)));`, command, args);

try {
  await click("button.host-row");
  await click("aside.details button.main"); // Connect
  await click("dialog button.main"); // Trust and connect
  await find(".xterm-helper-textarea");
  await click(".files-toggle");
  await until(async () => (await run(`return document.querySelector(".files-path input")?.value ?? ""`)).startsWith("/"), 10_000, "the home folder");
  check("the panel opens in the home folder", true);

  await run(`document.querySelector(".files-path input").value = ""`);
  await type(await find(".files-path input"), `${there}\uE007`);
  check("folders come before files", (await listed(["logs", "notes.txt"])).length === 2);

  await click(".files-tools button:nth-child(2)"); // New folder
  await type(await find("dialog input"), "backups\uE007");
  await listed(["backups", "logs", "notes.txt"]);
  check("a new folder is made", existsSync(join(there, "backups")));

  await pick("notes.txt");
  await click(".files-tools [aria-label^='Rename']");
  await find("dialog input");
  await run(`document.querySelector("dialog input").select()`);
  await type(await find("dialog input"), "todo.txt\uE007");
  await listed(["backups", "logs", "todo.txt"]);
  check("a file is renamed", readFileSync(join(there, "todo.txt"), "utf8") === "hello");

  await pick("logs");
  await click(".files-tools [aria-label^='Delete']");
  await find("dialog .risky");
  check("delete asks first, with Cancel as the default", await run(`return document.activeElement?.textContent === "Cancel"`));
  await click("dialog .risky");
  await listed(["backups", "todo.txt"]);
  check("a folder is deleted", !existsSync(join(there, "logs")));

  const reports = await transfer("upload_file", { local: join(here, "upload.bin"), folder: there });
  await click(".files-head [aria-label=Refresh]");
  await listed(["backups", "todo.txt", "upload.bin"]);
  check("a file is uploaded intact", readFileSync(join(there, "upload.bin")).equals(payload) && !existsSync(join(there, "upload.bin.ornith-part")));
  const last = reports.at(-1);
  check("an upload reports its progress", reports.length >= 2 && last?.done === payload.length && last?.total === payload.length);

  await transfer("download_file", { remote: join(there, "upload.bin"), local: join(here, "download.bin") });
  check("a file is downloaded intact", readFileSync(join(here, "download.bin")).equals(payload) && !existsSync(join(here, "download.bin.ornith-part")));
} catch (e) {
  console.error(e.message);
  check(e.message, false);
} finally {
  await close();
  rmSync(root, { recursive: true, force: true });
}

let failed = results.length < 9;
for (const [name, ok] of results) {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}`);
  failed ||= !ok;
}
process.exit(failed ? 1 : 0);
