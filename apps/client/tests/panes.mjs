// Checks split panes and find in output in the built app against a throwaway OpenSSH
// server: two sessions side by side in one tab, each with its own shell, and find
// after one million lines of output.
// Linux only. Same requirements as window.mjs:
//
//   npm run tauri build -- --no-bundle
//   npm run test:panes [path to the built app]
import { existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launch, sleep } from "./harness.mjs";

const marker = (name) => join(tmpdir(), `ornith-panes-${process.pid}-${name}`);
const [left, right] = [marker("left"), marker("right")];
const { find, findAll, click, type, until, run, close } = await launch({
  app: process.argv[2],
  hosts: ({ port, key }) => [{
    id: "h", name: "h", address: "127.0.0.1", port, user: "", group: "other",
    signIn: { type: "key", path: key }, route: [], onConnect: "", forwards: [],
  }],
});

const results = [];
const check = (name, ok) => results.push([name, ok]);
const terminals = () => findAll(".panes:not([hidden]) .xterm-helper-textarea");
const count = () => run(`return document.querySelector(".search-count")?.textContent ?? ""`);
const key = (code, target = ".panes:not([hidden]) .session:first-child .xterm-helper-textarea") => run(`
  document.querySelector(arguments[1]).dispatchEvent(new KeyboardEvent("keydown",
    { code: arguments[0], key: arguments[0].slice(3).toLowerCase(), ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));`, code, target);

try {
  await click("button.host-row");
  await click("aside.details button.main"); // Connect
  await click("dialog button.main"); // Trust and connect
  await find(".xterm-helper-textarea");
  await sleep(1000);
  await click(".tabs [aria-label^='Split']");
  await until(async () => (await terminals()).length === 2, 10_000, "the second pane");
  const boxes = await run(`return [...document.querySelectorAll(".panes:not([hidden]) .session")].map((s) => { const r = s.getBoundingClientRect(); return [r.left, r.width]; })`);
  check("two panes sit side by side", boxes.length === 2 && boxes[1][0] >= boxes[0][0] + boxes[0][1] - 4 && boxes.every(([, w]) => w > 300));

  await sleep(1500);
  const [one, two] = await terminals();
  await type(two, `touch ${right}\n`);
  await type(one, `touch ${left}\n`);
  await until(() => existsSync(left) && existsSync(right), 10_000, "both shells");
  check("each pane has its own working shell", true);

  // One million lines in the first pane, then find.
  await type(one, "seq 1 1000000; echo DONE-$((6*7))\n");
  await key("KeyF");
  const input = await find(".search input");
  await type(input, "DONE-42");
  const flood = performance.now();
  await until(async () => {
    await run(`const i = document.querySelector(".search input"); i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));`);
    return /of|Over/.test(await count());
  }, 60_000, "the end of the output");
  console.log(`one million lines shown in about ${Math.round(performance.now() - flood)} ms`);
  check("find sees the end of one million lines", /^1 of 1$/.test(await count()));

  await run(`const i = document.querySelector(".search input"); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set; set.call(i, ""); i.dispatchEvent(new Event("input", { bubbles: true }));`);
  const started = performance.now();
  await type(input, "999999");
  await until(async () => /of|Over|No match/.test(await count()), 10_000, "the search");
  const took = Math.round(performance.now() - started);
  console.log(`found "999999" in ${took} ms: ${await count()}`);
  check("find finds a line deep in the output", /^\d+ of \d+$/.test(await count()));

  await type(input, "\uE00C"); // Escape
  await sleep(200);
  check("Escape closes find", !(await run(`return !!document.querySelector(".search")`)));

  await type(two, "exit\n"); // a clean exit closes its pane
  await until(async () => (await terminals()).length === 1, 5000, "one pane left");
  check("closing a pane keeps the other", (await findAll(".tabs .tab")).length === 1);
} catch (e) {
  console.error(e.message);
  check(e.message, false);
} finally {
  await close();
  rmSync(left, { force: true });
  rmSync(right, { force: true });
}

let failed = results.length < 6;
for (const [name, ok] of results) {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}`);
  failed ||= !ok;
}
process.exit(failed ? 1 : 0);
