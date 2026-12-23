// Checks port forwards in the built app against a throwaway OpenSSH server: saved
// forwards start with the session, carry traffic, and say when a port is taken.
// Linux only. Same requirements as window.mjs:
//
//   npm run tauri build -- --no-bundle
//   npm run test:forwards [path to the built app]
import { connect, createServer } from "node:net";
import { launch, sleep } from "./harness.mjs";

const listen = (server) => new Promise((done) => server.listen(0, "127.0.0.1", () => done(server.address().port)));
const free = async () => { const s = createServer(); const port = await listen(s); s.close(); return port; };
// A server here that answers with what it was sent, in capitals.
const shouting = createServer((c) => c.on("data", (d) => c.write(d.toString().toUpperCase())));
const target = await listen(shouting);
// A port already in use, so one forward must fail.
const taken = createServer();
const takenPort = await listen(taken);
const [localPort, socksPort, remotePort] = [await free(), await free(), await free()];

/** Connects to `port` here and sends each step after the answer to the one before. Returns the last answer. */
const exchange = (port, steps) => new Promise((done, fail) => {
  const c = connect(port, "127.0.0.1");
  let answers = 0;
  c.on("error", fail);
  c.on("close", () => fail(new Error("closed")));
  c.on("data", (d) => {
    const next = steps[++answers];
    if (next) c.write(next);
    else { c.end(); done(d); }
  });
  c.on("connect", () => c.write(steps[0]));
});

const forward = (kind, bindPort, host = "", port = 0) => ({ kind, bindAddress: "127.0.0.1", bindPort, host, port });
const { find, click, until, run, close } = await launch({
  app: process.argv[2],
  hosts: ({ port, key }) => [{
    id: "h", name: "h", address: "127.0.0.1", port, user: "", group: "other",
    signIn: { type: "key", path: key }, route: [], onConnect: "",
    forwards: [
      forward("local", localPort, "127.0.0.1", target),
      forward("socks", socksPort),
      forward("remote", remotePort, "127.0.0.1", target),
      forward("local", takenPort, "127.0.0.1", target),
    ],
  }],
});

const results = [];
const check = (name, ok) => results.push([name, ok]);
try {
  await click("button.host-row");
  await click("aside.details button.main"); // Connect
  await click("dialog button.main"); // Trust and connect
  await find(".xterm-helper-textarea");
  const bar = await until(async () => {
    const shown = await run(`return [...document.querySelectorAll(".route-bar .forward")].map((f) => [f.textContent, f.classList.contains("bad")])`);
    return shown.length === 4 && shown;
  }, 10_000, "the forwards in the route bar");
  check("the route bar lists each forward", bar[0][0] === `127.0.0.1:${localPort} → 127.0.0.1:${target}` && bar[1][0] === `SOCKS on 127.0.0.1:${socksPort}`);
  check("a taken port is shown as a problem", bar[3][1] && bar[3][0].includes(`127.0.0.1:${takenPort}`) && !bar[0][1]);

  check("local forward carries traffic", (await exchange(localPort, ["hello"])).toString() === "HELLO");
  // The server listens on the remote port; it is on this same machine.
  check("remote forward carries traffic", (await exchange(remotePort, ["far"])).toString() === "FAR");
  const ask = Buffer.from([5, 1, 0, 1, 127, 0, 0, 1, target >> 8, target & 255]);
  check("SOCKS forward carries traffic", (await exchange(socksPort, [Buffer.from([5, 1, 0]), ask, "socks"])).toString() === "SOCKS");

  await click(".tabs button[aria-label^='Close']");
  await sleep(500);
  const stopped = await exchange(localPort, ["x"]).then(() => false, () => true);
  check("forwards stop with the session", stopped);
} catch (e) {
  console.error(e.message);
  check(e.message, false);
} finally {
  await close();
  shouting.close();
  taken.close();
}

let failed = results.length < 6;
for (const [name, ok] of results) {
  console.log(`${ok ? "pass" : "FAIL"}  ${name}`);
  failed ||= !ok;
}
process.exit(failed ? 1 : 0);
