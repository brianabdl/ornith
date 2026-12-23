// Checks quick connect in the built app against a throwaway OpenSSH server: typing
// an address in the palette connects without saving a host, and saving is offered.
// Linux only. Same requirements as window.mjs:
//
//   npm run tauri build -- --no-bundle
//   npm run test:quick [path to the built app]
import { existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launch, sleep } from "./harness.mjs";

const marker = join(tmpdir(), `ornith-quick-${process.pid}`);
rmSync(marker, { force: true });
let port;
const { run, until, find, findAll, click, type, close } = await launch({
  app: process.argv[2],
  hosts: (server) => {
    port = server.port;
    return [{
      id: "saved", name: "saved", address: "192.0.2.1", port: 22, user: "", group: "other",
      signIn: { type: "automatic" }, route: [], onConnect: "",
    }];
  },
});

const results = [];
const check = (name, ok) => results.push([name, ok]);
const options = () => run(`return [...document.querySelectorAll("#palette-list [role=option] b")].map((b) => b.textContent)`);
try {
  await find("button.host-row");
  await click("button.find");
  await type(await find(".palette-search input"), `127.0.0.1:${port}`);
  const offered = await until(async () => { const o = await options(); return o.length && o; }, 5000, "the palette");
  check("palette offers to connect and to save", offered[0] === `Connect to 127.0.0.1:${port}` && offered[1] === `Save 127.0.0.1:${port} as a host`);

  await type(await find(".palette-search input"), "\uE007"); // Enter
  await click("dialog button.main"); // Trust and connect
  const terminal = await find(".xterm-helper-textarea");
  await sleep(1500);
  await type(terminal, `touch ${marker}\n`);
  await until(() => existsSync(marker), 10_000, "the shell");
  check("Enter connects and the shell works", true);
  const tab = await run(`return document.querySelector(".tabs .tab.current")?.textContent ?? ""`);
  check("the tab is named after the address", tab.includes(`127.0.0.1:${port}`));

  await click(".tabs .home-button"); // back to the host list
  await sleep(300);
  check("nothing was saved", (await findAll("button.host-row")).length === 1);

  await click("button.find");
  await type(await find(".palette-search input"), `deploy@example.org:2200`);
  await until(async () => (await options()).length, 5000, "the palette");
  await run(`[...document.querySelectorAll("#palette-list [role=option]")].find((o) => o.textContent.startsWith("Save"))?.click()`);
  const form = await until(() => run(`
    const f = document.querySelector("dialog form");
    return f && [...f.querySelectorAll("input")].map((i) => i.value).filter(Boolean).join(" ");`), 5000, "the host form");
  check("Save opens the host form filled in", form.includes("example.org") && form.includes("deploy") && form.includes("2200"));

} catch (e) {
  console.error(e.message);
  check(e.message, false);
} finally {
  await close();
  rmSync(marker, { force: true });
}

let failed = results.length < 5;
for (const [name, ok] of results) {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}`);
  failed ||= !ok;
}
process.exit(failed ? 1 : 0);
