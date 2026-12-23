// Checks the route editor in the built app against a throwaway OpenSSH server and a
// small SOCKS5 proxy: stops are reordered by dragging or with the keyboard, each stop
// is tested on its own, and a saved route opens unchanged.
// Linux only. Same requirements as window.mjs:
//
//   npm run tauri build -- --no-bundle
//   npm run test:route [path to the built app]
import { connect, createServer } from "node:net";
import { launch, sleep } from "./harness.mjs";

// A SOCKS5 proxy without sign-in, CONNECT by IPv4 or name only.
const proxy = createServer((client) => {
  client.once("data", () => {
    client.write(Buffer.from([5, 0]));
    client.once("data", (ask) => {
      const named = ask[3] === 3;
      const host = named ? ask.subarray(5, 5 + ask[4]).toString() : [...ask.subarray(4, 8)].join(".");
      const port = ask.readUInt16BE(named ? 5 + ask[4] : 8);
      const far = connect(port, host, () => {
        client.write(Buffer.from([5, 0, 0, 1, 0, 0, 0, 0, 0, 0]));
        client.pipe(far).pipe(client);
      });
      far.on("error", () => client.destroy());
    });
  });
});
const proxyPort = await new Promise((done) => proxy.listen(0, "127.0.0.1", () => done(proxy.address().port)));
const dead = await new Promise((done) => { const s = createServer(); s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => done(p)); }); });

const { find, click, type, drag, until, run, close } = await launch({
  app: process.argv[2],
  hosts: ({ port, key }) => {
    const host = (id, route) => ({
      id, name: id, address: "127.0.0.1", port, user: "", group: "other",
      signIn: { type: "key", path: key }, route, onConnect: "", forwards: [],
    });
    return [host("bastion", []), host("app", [{ type: "socks5", host: "127.0.0.1", port: proxyPort }, { type: "jump", hostId: "bastion" }])];
  },
});

const results = [];
const check = (name, ok) => results.push([name, ok]);
const summary = () => run(`return document.querySelector(".route-summary")?.textContent.replace(/\\s+/g, " ")`);
const result = (i) => run(`return document.querySelectorAll(".route-stop")[arguments[0]]?.querySelector(".stop-result")?.textContent ?? ""`, i);
const openForm = async () => {
  await run(`[...document.querySelectorAll("button.host-row")].find((r) => r.textContent.includes("app") && !r.textContent.includes("bastion app"))?.click()`);
  await sleep(200);
  await run(`[...document.querySelectorAll("aside.details button")].find((b) => b.textContent.includes("Edit"))?.click()`);
  await find(".route-editor");
};

try {
  await find("button.host-row");
  await openForm();
  check("a saved route opens unchanged", (await summary()) === "This device → SOCKS5 proxy → bastion → app");

  // Drag the jump host above the proxy.
  const rows = await run(`return [...document.querySelectorAll(".route-stop")].map((r) => r.getBoundingClientRect().top)`);
  await drag(".route-stop:nth-of-type(2) .grip", Math.round(rows[0] - rows[1] - 10));
  await until(async () => (await summary()) === "This device → bastion → SOCKS5 proxy → app", 3000, "the dragged order").catch(() => {});
  check("dragging a stop moves it", (await summary()) === "This device → bastion → SOCKS5 proxy → app");

  // Move it back with the keyboard.
  await run(`document.querySelectorAll(".route-stop .grip")[0].focus()`);
  await type(await find(".route-stop .grip"), "\uE015"); // Arrow down
  await until(async () => (await summary()) === "This device → SOCKS5 proxy → bastion → app", 3000, "the keyboard order");
  check("the arrow keys move a stop", true);

  await run(`document.querySelectorAll(".route-stop")[0].querySelector(".stop-head button.bare").click()`);
  const first = await until(async () => { const r = await result(0); return r && r !== "Testing…" && r; }, 10_000, "the first stop's test");
  check("the first stop is tested on its own", /^Reached in \d+ ms$/.test(first));

  await run(`document.querySelectorAll(".route-stop")[1].querySelector(".stop-head button.bare").click()`);
  await click("dialog[open] button.main:not([type=submit])"); // Trust bastion's new key
  const second = await until(async () => { const r = await result(1); return /Reached|not|fail|refused/i.test(r) && r; }, 10_000, "the jump host's test");
  check("testing up to the jump host signs in to it after its key is trusted", /^Reached in \d+ ms$/.test(second));

  // A dead proxy fails at the first stop.
  const port = await run(`return document.querySelectorAll(".route-stop")[0].querySelector("input[type=number]") && true`);
  await run(`
    const input = document.querySelectorAll(".route-stop")[0].querySelector("input[type=number]");
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    set.call(input, arguments[0]);
    input.dispatchEvent(new Event("input", { bubbles: true }));`, String(dead));
  check("editing a stop clears old results", port && (await result(0)) === "");
  await run(`document.querySelectorAll(".route-stop")[0].querySelector(".stop-head button.bare").click()`);
  const broken = await until(async () => { const r = await result(0); return r && r !== "Testing…" && r; }, 10_000, "the broken stop's test");
  check("a dead proxy is reported at its stop", !broken.startsWith("Reached") && await run(`return document.querySelectorAll(".route-stop")[0].querySelector(".stop-result").classList.contains("bad")`));
} catch (e) {
  console.error(e.message);
  check(e.message, false);
} finally {
  await close();
  proxy.close();
}

let failed = results.length < 7;
for (const [name, ok] of results) {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}`);
  failed ||= !ok;
}
process.exit(failed ? 1 : 0);
