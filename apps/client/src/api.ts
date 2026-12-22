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
export const deleteHost = (id: string) => invoke<void>("delete_host", { id });
export const importSshConfig = () => invoke<{ added: number; notes: string[] }>("import_ssh_config");
export const rememberSecret = (key: string, value: string) => invoke<void>("remember_secret", { key, value });
export const trustServer = ({ host, port, key }: TrustNeed) => invoke<void>("trust_server", { host, port, key });
export const testRoute = (hostId: string, onStep: (step: Step) => void) =>
  invoke<void>("test_route", { hostId, steps: channel(onStep) });

export const openSession = (
  session: string,
  hostId: string,
  columns: number,
  rows: number,
  on: {
    step: (step: Step) => void;
    output: (bytes: Uint8Array) => void;
    ended: (code: number | null) => void;
  },
) =>
  invoke<void>("open_session", {
    session,
    hostId,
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
