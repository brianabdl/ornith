// Takes the screenshots in docs/screenshots from the built app, with sample hosts and
// a throwaway OpenSSH server. Linux only; needs the same tools as the window test.
//
//   npm run tauri build -- --no-bundle
//   npm run screenshots [path to the built app]
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launch, sleep } from "./harness.mjs";

const out = new URL("../../../docs/screenshots/", import.meta.url).pathname;
mkdirSync(out, { recursive: true });

// A small project for the session screenshot, so it shows nothing from this machine.
const home = mkdtempSync(join(tmpdir(), "ornith-demo-"));
process.on("exit", () => rmSync(home, { recursive: true, force: true }));
const project = join(home, "shop-api");
mkdirSync(join(project, "src"), { recursive: true });
const git = (...args) =>
  execFileSync("git", ["-C", project, ...args], {
    env: { ...process.env, GIT_AUTHOR_NAME: "Demo", GIT_AUTHOR_EMAIL: "demo@example.com", GIT_COMMITTER_NAME: "Demo", GIT_COMMITTER_EMAIL: "demo@example.com" },
  });
git("init", "-q", "-b", "main");
for (const [file, message] of [
  ["src/server.ts", "Start the HTTP server"],
  ["src/orders.ts", "Add the orders endpoint"],
  ["src/payments.ts", "Take card payments"],
  ["Dockerfile", "Build a container image"],
  ["src/health.ts", "Report health to the load balancer"],
]) {
  writeFileSync(join(project, file), `// ${message}\n`.repeat(file.length * 7));
  git("add", ".");
  git("commit", "-q", "-m", message);
}
git("tag", "v1.4.0");

// Every session gets a plain bash with a fixed prompt in that folder.
const prompt = String.raw`\[\e[1;32m\]deploy@api-1\[\e[0m\]:\[\e[1;34m\]\w\[\e[0m\]\$ `;
const shell = `cd ${project} && exec env -i TERM="$TERM" HOME=${home} LANG=C.UTF-8 PS1='${prompt}' bash --norc --noprofile -i`;

const { find, findAll, click, type, screenshot, run, until, close } = await launch({
  app: process.argv[2],
  sshdOptions: [`ForceCommand ${shell}`],
  hosts: ({ port }) => {
    const local = { address: "localhost", port, user: "", signIn: { type: "automatic" }, onConnect: "" };
    const sample = (id, name, group, address, user, route) =>
      ({ id, name, group, address, port: 22, user, signIn: { type: "automatic" }, route, onConnect: "" });
    return [
      { ...local, id: "bastion", name: "bastion", group: "production", route: [] },
      { ...local, id: "api-1", name: "api-1", group: "production", route: [{ type: "jump", hostId: "bastion" }] },
      sample("db", "db-primary", "production", "10.0.4.12", "postgres", [{ type: "jump", hostId: "bastion" }]),
      sample("web", "staging-web", "staging", "staging.example.dev", "deploy", [{ type: "cloudflare", hostname: "ssh.example.dev", tokenId: null }]),
      sample("queue", "staging-queue", "staging", "10.1.0.7", "deploy", [{ type: "socks5", host: "127.0.0.1", port: 1080 }]),
      sample("nas", "nas", "other", "nas.home.arpa", "admin", [{ type: "cloudflare", hostname: "nas.example.net", tokenId: null }]),
      sample("ci", "ci-runner", "other", "ci-runner.invalid", "ci", []),
    ];
  },
});

const trustAll = async () => {
  if ((await findAll("dialog[open] button.main")).length) await click("dialog[open] button.main");
};
const select = (name) =>
  until(() => run(`
    const row = [...document.querySelectorAll("button.host-row")].find((r) => r.querySelector("b")?.textContent === arguments[0]);
    row?.click();
    return !!row;
  `, name), 10_000, name);

try {
  // Hosts: one route that works, one that fails at its only stop.
  await select("ci-runner");
  await click("aside.details button:not(.main):not(.bare)"); // Test route
  await until(async () => (await run("return document.body.innerText")).includes("Failed"), 15_000, "the failed test");

  await select("api-1");
  await click("aside.details button:not(.main):not(.bare)");
  await until(async () => {
    await trustAll();
    return run(`return !document.querySelector("aside.details button[disabled]") && !document.querySelector("dialog[open]")`);
  }, 15_000, "the route test");
  await sleep(300);
  await screenshot(join(out, "hosts.png"));

  await select("ci-runner");
  await sleep(300);
  await screenshot(join(out, "failed-route.png"));
  await select("api-1");

  // A session through the jump host.
  await click("aside.details button.main"); // Connect
  const terminal = await find(".xterm-helper-textarea");
  await sleep(800);
  await type(terminal, "clear; git log --graph --oneline --decorate --color\n");
  await sleep(400);
  await type(terminal, "wc -l src/*.ts Dockerfile\n");
  await sleep(800);
  await screenshot(join(out, "session.png"));
  console.log(`Saved the screenshots in ${out}`);
} finally {
  await close();
}
process.exit(0);
