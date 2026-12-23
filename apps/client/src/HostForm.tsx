import { useState } from "react";
import { type ForwardKind, type Group, type Host, type HostForward, type SignIn, type Stop, asProblem, saveHost } from "./api";
import { Dialog } from "./dialogs";
import { IconButton } from "./icons";

const blank: Host = {
  id: "", name: "", address: "", port: 22, user: "", group: "other",
  signIn: { type: "automatic" }, route: [], onConnect: "", forwards: [],
};

const newStop: Record<Stop["type"], (hosts: Host[]) => Stop> = {
  cloudflare: () => ({ type: "cloudflare", hostname: "", tokenId: null }),
  jump: (hosts) => ({ type: "jump", hostId: hosts[0]?.id ?? "" }),
  socks5: () => ({ type: "socks5", host: "127.0.0.1", port: 1080 }),
  httpProxy: () => ({ type: "httpProxy", host: "", port: 8080 }),
};

const newForward: Record<ForwardKind, () => HostForward> = {
  local: () => ({ kind: "local", bindAddress: "127.0.0.1", bindPort: 8080, host: "127.0.0.1", port: 80 }),
  remote: () => ({ kind: "remote", bindAddress: "127.0.0.1", bindPort: 8080, host: "127.0.0.1", port: 3000 }),
  socks: () => ({ kind: "socks", bindAddress: "127.0.0.1", bindPort: 1080, host: "", port: 0 }),
};
const forwardLabel: Record<ForwardKind, [string, string]> = {
  local: ["Local forward", "Listen here, connect from the server to"],
  remote: ["Remote forward", "Listen on the server, connect from here to"],
  socks: ["SOCKS proxy", "Listen here; connections leave from the server"],
};

function ForwardFields({ forward, change }: { forward: HostForward; change: (f: HostForward) => void }) {
  const set = (part: Partial<HostForward>) => change({ ...forward, ...part });
  const [title, help] = forwardLabel[forward.kind];
  return (
    <>
      <p className="forward-title"><b>{title}</b><span className="quiet">{help}</span></p>
      <label className="field grow">Listen on
        <input className="mono" required value={forward.bindAddress} aria-label={`${title}: listen address`} onChange={(e) => set({ bindAddress: e.target.value })} />
      </label>
      <label className="field port">Port
        <input type="number" min={0} max={65535} required value={forward.bindPort} aria-label={`${title}: listen port`} onChange={(e) => set({ bindPort: Number(e.target.value) })} />
      </label>
      {forward.kind !== "socks" && (
        <>
          <label className="field grow">Connect to
            <input className="mono" required value={forward.host} aria-label={`${title}: connect to`} onChange={(e) => set({ host: e.target.value })} />
          </label>
          <label className="field port">Port
            <input type="number" min={1} max={65535} required value={forward.port} aria-label={`${title}: connect port`} onChange={(e) => set({ port: Number(e.target.value) })} />
          </label>
        </>
      )}
    </>
  );
}

function StopFields({ stop, hosts, change }: { stop: Stop; hosts: Host[]; change: (s: Stop) => void }) {
  if (stop.type === "jump") {
    return (
      <label className="field grow">Jump host
        <select value={stop.hostId} onChange={(e) => change({ ...stop, hostId: e.target.value })}>
          {hosts.map((h) => <option key={h.id} value={h.id}>{h.name}</option>)}
        </select>
      </label>
    );
  }
  if (stop.type === "cloudflare") {
    return (
      <>
        <label className="field grow">Tunnel hostname
          <input required value={stop.hostname} placeholder="ssh.example.com" onChange={(e) => change({ ...stop, hostname: e.target.value })} />
        </label>
        <label className="field grow">Service token ID, if it needs one
          <input value={stop.tokenId ?? ""} onChange={(e) => change({ ...stop, tokenId: e.target.value || null })} />
        </label>
      </>
    );
  }
  return (
    <>
      <label className="field grow">{stop.type === "socks5" ? "SOCKS5 proxy" : "HTTP proxy"}
        <input required value={stop.host} placeholder="proxy.example.com" onChange={(e) => change({ ...stop, host: e.target.value })} />
      </label>
      <label className="field port">Port
        <input type="number" min={1} max={65535} required value={stop.port} onChange={(e) => change({ ...stop, port: Number(e.target.value) })} />
      </label>
    </>
  );
}

export function HostForm({ host, hosts, onSaved, onClose }: {
  host: Host | null;
  hosts: Host[];
  onSaved: (host: Host) => void;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState({ ...blank, ...host });
  const [error, setError] = useState("");
  const set = (change: Partial<Host>) => setDraft((d) => ({ ...d, ...change }));
  const setRoute = (change: (route: Stop[]) => Stop[]) => setDraft((d) => ({ ...d, route: change([...d.route]) }));
  const others = hosts.filter((h) => h.id !== draft.id);
  const title = host?.id ? `Edit ${host.name}` : "Add a host";

  async function save() {
    try {
      onSaved(await saveHost(draft));
    } catch (e) {
      setError(asProblem(e).title);
    }
  }

  return (
    <Dialog label={title} className="wide" onClose={onClose}>
      <form
        className="dialog-body"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <h2 className="dialog-title">{title}</h2>
        <div className="fields">
          <label className="field grow">Name
            <input data-focus required value={draft.name} placeholder="api-prod" onChange={(e) => set({ name: e.target.value })} />
          </label>
          <label className="field">Group
            <select value={draft.group} onChange={(e) => set({ group: e.target.value as Group })}>
              <option value="production">Production</option>
              <option value="staging">Staging</option>
              <option value="other">Other</option>
            </select>
          </label>
        </div>
        <div className="fields">
          <label className="field grow">Address
            <input required value={draft.address} placeholder="203.0.113.24" onChange={(e) => set({ address: e.target.value })} />
          </label>
          <label className="field port">Port
            <input type="number" min={1} max={65535} required value={draft.port} onChange={(e) => set({ port: Number(e.target.value) })} />
          </label>
        </div>
        <div className="fields">
          <label className="field grow">User
            <input value={draft.user} placeholder="Same as on this device" onChange={(e) => set({ user: e.target.value })} />
          </label>
          <label className="field grow">Sign in with
            <select
              value={draft.signIn.type}
              onChange={(e) => {
                const type = e.target.value as SignIn["type"];
                set({ signIn: type === "key" ? { type, path: "~/.ssh/id_ed25519" } : { type } });
              }}
            >
              <option value="automatic">SSH agent or usual keys</option>
              <option value="key">A key file</option>
              <option value="password">A password</option>
            </select>
          </label>
        </div>
        {draft.signIn.type === "key" && (
          <label className="field">Key file
            <input required value={draft.signIn.path} onChange={(e) => set({ signIn: { type: "key", path: e.target.value } })} />
          </label>
        )}

        <fieldset>
          <legend>Route</legend>
          {draft.route.length === 0 && <p className="quiet">Direct. Add a stop if something sits between you and the server.</p>}
          {draft.route.map((stop, i) => (
            <div key={i} className="stop-row">
              <StopFields stop={stop} hosts={others} change={(s) => setRoute((r) => r.with(i, s))} />
              {i > 0 && (
                <IconButton icon="up" label="Move this stop earlier" onClick={() => setRoute((r) => r.with(i, r[i - 1]!).with(i - 1, stop))} />
              )}
              <IconButton icon="close" label="Remove this stop" onClick={() => setRoute((r) => r.toSpliced(i, 1))} />
            </div>
          ))}
          <div className="add-stops">
            {([["cloudflare", "Cloudflare Tunnel"], ["jump", "Jump host"], ["socks5", "SOCKS5 proxy"], ["httpProxy", "HTTP proxy"]] as const).map(([type, label]) => (
              <button
                key={type}
                type="button"
                disabled={type === "jump" && others.length === 0}
                title={type === "jump" && others.length === 0 ? "Add the jump host first" : undefined}
                onClick={() => setRoute((r) => [...r, newStop[type](others)])}
              >
                {label}
              </button>
            ))}
          </div>
        </fieldset>

        <fieldset>
          <legend>Forwards</legend>
          {draft.forwards.length === 0 && <p className="quiet">None. Forwards start with each session and stop when it closes.</p>}
          {draft.forwards.map((forward, i) => (
            <div key={i} className="stop-row forward-row">
              <ForwardFields forward={forward} change={(f) => set({ forwards: draft.forwards.with(i, f) })} />
              <IconButton icon="close" label="Remove this forward" onClick={() => set({ forwards: draft.forwards.toSpliced(i, 1) })} />
            </div>
          ))}
          {draft.forwards.some((f) => !["127.0.0.1", "::1", "localhost"].includes(f.bindAddress.trim())) && (
            <p className="bad">A forward that listens on an address other than 127.0.0.1 can be used by other machines on your network.</p>
          )}
          <div className="add-stops">
            {(["local", "remote", "socks"] as const).map((kind) => (
              <button key={kind} type="button" onClick={() => set({ forwards: [...draft.forwards, newForward[kind]()] })}>
                {forwardLabel[kind][0]}
              </button>
            ))}
          </div>
        </fieldset>

        <label className="field">Run after connecting
          <input className="mono" value={draft.onConnect} placeholder="tmux attach" onChange={(e) => set({ onConnect: e.target.value })} />
        </label>
        {error && <p className="bad" role="alert">{error}</p>}
        <div className="actions">
          <button type="button" className="bare" onClick={onClose}>Cancel</button>
          <button type="submit" className="main">Save host</button>
        </div>
      </form>
    </Dialog>
  );
}
