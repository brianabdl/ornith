// Checks the paste guard in the built app against a throwaway OpenSSH server.
// Several lines pasted into a production host must ask first; other hosts paste at once.
// Linux only. Same requirements as window.mjs:
//
//   npm run tauri build -- --no-bundle
//   npm run test:paste [path to the built app]
import { existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launch, sleep } from "./harness.mjs";

const app = process.argv[2];
const marker = (name) => join(tmpdir(), `ornith-paste-${process.pid}-${name}`);

/** Opens a session on a host in `group`, then pastes `text` as the clipboard would. */
async function session(group, steps) {
  const { run, until, find, click, type, close } = await launch({
    app,
    hosts: ({ port, key }) => [{
      id: "h", name: "h", address: "127.0.0.1", port, user: "", group,
      signIn: { type: "key", path: key }, route: [], onConnect: "",
    }],
  });
  try {
    await click("button.host-row");
    await click("aside.details button.main"); // Connect
    await click("dialog button.main"); // Trust and connect
    const terminal = await find(".xterm-helper-textarea");
    await sleep(1500); // the shell needs a moment before it reads input
    const paste = (text) =>
      run(
        `const t = new DataTransfer(); t.setData("text/plain", arguments[0]);
         document.querySelector(".xterm-helper-textarea").dispatchEvent(
           new ClipboardEvent("paste", { clipboardData: t, bubbles: true, cancelable: true }));`,
        text,
      );
    const dialog = () => run(`return !!document.querySelector("dialog[open] .paste-preview")`);
    // Shells treat pasted text as typed text only, so Enter is pressed separately.
    const enter = () => type(terminal, "\n");
    await steps({ paste, dialog, click, until, enter });
  } finally {
    await close();
  }
}

const results = [];
const check = (name, ok) => results.push([name, ok]);
const one = marker("one"), two = marker("two"), refused = marker("refused"), allowed = marker("allowed"), plain = marker("plain");
for (const f of [one, `${one}2`, two, refused, `${refused}2`, allowed, plain]) rmSync(f, { force: true });

try {
  await session("production", async ({ paste, dialog, click, until, enter }) => {
    await paste(`touch ${plain}\n`); // a single line, with or without its Enter
    await enter();
    await until(() => existsSync(plain), 5000, "a single pasted line");
    check("production: one line pastes at once", !(await dialog()));

    await paste(`touch ${refused}\ntouch ${refused}2\n`);
    await until(dialog, 5000, "the paste dialog");
    await click("dialog button.main"); // Cancel is the default
    await sleep(1000);
    check("production: Cancel pastes nothing", !existsSync(refused) && !(await dialog()));

    await paste(`touch ${allowed}\ntouch ${two}\n`);
    await until(dialog, 5000, "the paste dialog");
    await click("dialog button.risky");
    await enter();
    await until(() => existsSync(allowed) && existsSync(two), 5000, "the confirmed paste");
    check("production: Paste runs every line", true);
  });
  await session("other", async ({ paste, dialog, until, enter }) => {
    await paste(`touch ${one}\ntouch ${one}2\n`);
    await enter();
    await until(() => existsSync(one) && existsSync(`${one}2`), 5000, "the paste on an ordinary host");
    check("other: several lines paste without asking", !(await dialog()));
  });
} catch (e) {
  console.error(e.message);
  check(e.message, false);
}
for (const f of [one, `${one}2`, two, refused, `${refused}2`, allowed, plain]) rmSync(f, { force: true });

let failed = false;
for (const [name, ok] of results) {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}`);
  failed ||= !ok;
}
process.exit(failed || results.length < 4 ? 1 : 0);
