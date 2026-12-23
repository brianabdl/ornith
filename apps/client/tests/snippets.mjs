// Checks snippets in the built app against a throwaway OpenSSH server: a saved
// command survives a restart, is found by search, and pastes without running.
// Linux only. Same requirements as window.mjs:
//
//   npm run tauri build -- --no-bundle
//   npm run test:snippets [path to the built app]
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launch, sleep } from "./harness.mjs";

const marker = join(tmpdir(), `ornith-snippet-${process.pid}`);
rmSync(marker, { force: true });
const results = [];
const check = (name, ok) => results.push([name, ok]);
const hosts = ({ port, key }) => [{
  id: "h", name: "h", address: "127.0.0.1", port, user: "", group: "other",
  signIn: { type: "key", path: key }, route: [], onConnect: "",
}];
const options = (run) => run(`return [...document.querySelectorAll("#palette-list [role=option] b")].map((b) => b.textContent)`);

// Both runs share one data folder, as two starts of the app would.
const data = mkdtempSync(join(tmpdir(), "ornith-data-"));
process.on("exit", () => rmSync(data, { recursive: true, force: true }));

// First run: save a snippet.
{
  const { find, click, type, until, run, close } = await launch({ app: process.argv[2], hosts, data });
  try {
    await find("button.host-row");
    await click("button.find");
    await type(await find(".palette-search input"), "Snippets\uE007");
    await type(await find("dialog form input"), "Touch marker");
    await type(await find("dialog form textarea"), `touch ${marker}\n`);
    await click("dialog form button[type=submit]");
    await until(() => run(`return document.querySelectorAll(".snippet-list li").length === 1`), 5000, "the saved snippet");
    check("a snippet is saved", true);
  } catch (e) {
    console.error(e.message);
    check(e.message, false);
  } finally {
    await close();
  }
}

// Second run, same data: the snippet is still there and pastes without Enter.
{
  const { find, click, type, until, run, close } = await launch({ app: process.argv[2], hosts, data });
  try {
    await click("button.host-row");
    await click("aside.details button.main"); // Connect
    await click("dialog button.main"); // Trust and connect
    const terminal = await find(".xterm-helper-textarea");
    await sleep(1500);
    await click(`.tabs button[aria-label^="New session"]`); // opens the palette, as Ctrl+Shift+K does
    const input = await find(".palette-search input");
    await type(input, "marker");
    const found = await until(async () => { const o = await options(run); return o.length && o; }, 5000, "the palette");
    check("search finds the snippet after a restart", found[0] === "Touch marker");
    await type(input, "\uE007");
    await sleep(1500);
    check("pasting does not run it", !existsSync(marker));
    await type(terminal, "\uE007");
    await until(() => existsSync(marker), 5000, "the command after Enter");
    check("Enter runs the pasted command", true);
  } catch (e) {
    console.error(e.message);
    check(e.message, false);
  } finally {
    await close();
    rmSync(marker, { force: true });
  }
}

let failed = results.length < 4;
for (const [name, ok] of results) {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}`);
  failed ||= !ok;
}
process.exit(failed ? 1 : 0);
