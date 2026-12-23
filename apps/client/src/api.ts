import { Channel, invoke } from "@tauri-apps/api/core";

export type Group = "production" | "staging" | "other";
export type SignIn = { type: "automatic" } | { type: "key"; path: string } | { type: "password" };
export type Stop =
  | { type: "jump"; hostId: string }
  | { type: "socks5"; host: string; port: number }
  | { type: "httpProxy"; host: string; port: number }
  | { type: "cloudflare"; hostname: string; tokenId: string | null };

export interface Host {
  id: string;
  name: string;
  address: string;
  port: number;
  user: string;
  group: Group;
  signIn: SignIn;
  route: Stop[];
  onConnect: string;
  forwards: HostForward[];
}

export type ForwardKind = "local" | "remote" | "socks";
export interface HostForward {
  kind: ForwardKind;
  bindAddress: string;
  bindPort: number;
  host: string;
  port: number;
}
/** How a saved forward went when its session opened. */
export interface Forwarding {
  kind: ForwardKind;
  listening: string | null;
  to: string;
  problem: string | null;
}

export type SecretNeed = { type: "secret"; key: string; label: string };
export type TrustNeed = {
  type: "trust";
  host: string;
  port: number;
  key: string;
  fingerprint: string;
  trusted: string[];
};
export interface Problem {
  title: string;
  help: string;
  stop: number | null;
  needs: SecretNeed | TrustNeed | null;
}
export interface Step {
  stop: number;
  milliseconds: number;
}

/** Commands fail with a Problem or a plain sentence. Both become a Problem here. */
export function asProblem(error: unknown): Problem {
  if (error && typeof error === "object" && "title" in error) return error as Problem;
  return { title: String(error), help: "", stop: null, needs: null };
}

function channel<T>(listen: (message: T) => void) {
  const c = new Channel<T>();
  c.onmessage = listen;
  return c;
}

export const listHosts = () => invoke<Host[]>("list_hosts");
export const saveHost = (host: Host) => invoke<Host>("save_host", { host });
export interface Snippet {
  id: string;
  name: string;
  command: string;
}
export const listSnippets = () => invoke<Snippet[]>("list_snippets");
export const saveSnippet = (snippet: Snippet) => invoke<Snippet>("save_snippet", { snippet });
export const deleteSnippet = (id: string) => invoke<void>("delete_snippet", { id });
export const deleteHost = (id: string) => invoke<void>("delete_host", { id });
export const importSshConfig = () => invoke<{ added: number; notes: string[] }>("import_ssh_config");
export const rememberSecret = (key: string, value: string) => invoke<void>("remember_secret", { key, value });
export const trustServer = ({ host, port, key }: TrustNeed) => invoke<void>("trust_server", { host, port, key });
export const testRoute = (host: Host, onStep: (step: Step) => void) =>
  invoke<void>("test_route", { host, steps: channel(onStep) });

/** Tests the first `count` stops of `host` as it stands, saved or not. */
export const testStops = (host: Host, count: number, onStep: (step: Step) => void) =>
  invoke<void>("test_stops", { host, count, steps: channel(onStep) });
export const openSession = (
  session: string,
  host: Host,
  columns: number,
  rows: number,
  on: {
    step: (step: Step) => void;
    output: (bytes: Uint8Array) => void;
    ended: (code: number | null) => void;
  },
) =>
  invoke<Forwarding[]>("open_session", {
    session,
    host,
    columns,
    rows,
    steps: channel(on.step),
    output: channel<ArrayBuffer | number[]>((data) => on.output(new Uint8Array(data))),
    ended: channel<{ code: number | null }>(({ code }) => on.ended(code)),
  });

export const typeText = (session: string, text: string) => invoke<void>("type_text", { session, text });
export const resize = (session: string, columns: number, rows: number) =>
  invoke<void>("resize", { session, columns, rows });
export const drawn = (session: string, bytes: number) => invoke<void>("drawn", { session, bytes });
export const closeSession = (session: string) => invoke<void>("close_session", { session });

/**
 * Reads `[user@]host[:port]` as typed in the palette. The host is not saved; its id
 * starts with "quick:", which the app accepts in place of a saved host.
 */
export function quickHost(text: string): Host | null {
  const found = /^(?:([^@\s]+)@)?([A-Za-z0-9.-]+|\[[0-9A-Fa-f:.]+\])(?::(\d{1,5}))?$/.exec(text.trim());
  if (!found) return null;
  const [, user = "", address = "", port = "22"] = found;
  const number = Number(port);
  if (number < 1 || number > 65535 || !user && !/[.[]/.test(address) && address !== "localhost") return null;
  const bare = address.replace(/^\[|\]$/g, "");
  const name = `${user ? `${user}@` : ""}${bare}${number === 22 ? "" : `:${number}`}`;
  return {
    id: `quick:${name}`, name, address: bare, port: number, user, group: "other",
    signIn: { type: "automatic" }, route: [], onConnect: "", forwards: [],
  };
}

export interface FileEntry {
  name: string;
  kind: "folder" | "file" | "link" | "other";
  size: number;
  /** Seconds since 1970. */
  modified: number | null;
}
export interface Listing {
  path: string;
  entries: FileEntry[];
}
export interface Transferred {
  done: number;
  total: number;
}
/** `path` empty means the user's home folder. */
export const listFiles = (session: string, path: string) => invoke<Listing>("list_files", { session, path });
export const makeFolder = (session: string, path: string) => invoke<void>("make_folder", { session, path });
export const renameFile = (session: string, from: string, to: string) => invoke<void>("rename_file", { session, from, to });
export const deleteFile = (session: string, path: string) => invoke<void>("delete_file", { session, path });
export const uploadFile = (session: string, local: string, folder: string, onProgress: (p: Transferred) => void) =>
  invoke<string>("upload_file", { session, local, folder, progress: channel(onProgress) });
export const downloadFile = (session: string, remote: string, local: string, onProgress: (p: Transferred) => void) =>
  invoke<void>("download_file", { session, remote, local, progress: channel(onProgress) });
export const joinPath = (folder: string, name: string) => (folder.endsWith("/") ? folder + name : `${folder}/${name}`);
