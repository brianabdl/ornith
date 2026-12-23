import { type PointerEvent as ReactPointerEvent, useEffect, useRef, useState } from "react";
import * as api from "./api";
import { SecretDialog, TrustDialog } from "./dialogs";
import { Icon, IconButton } from "./icons";
import { hops } from "./route";

const newStop: Record<api.Stop["type"], (hosts: api.Host[]) => api.Stop> = {
  cloudflare: () => ({ type: "cloudflare", hostname: "", tokenId: null }),
  jump: (hosts) => ({ type: "jump", hostId: hosts[0]?.id ?? "" }),
  socks5: () => ({ type: "socks5", host: "127.0.0.1", port: 1080 }),
  httpProxy: () => ({ type: "httpProxy", host: "", port: 8080 }),
};
const kinds = [["cloudflare", "Cloudflare Tunnel"], ["jump", "Jump host"], ["socks5", "SOCKS5 proxy"], ["httpProxy", "HTTP proxy"]] as const;

function StopFields({ stop, hosts, change }: { stop: api.Stop; hosts: api.Host[]; change: (s: api.Stop) => void }) {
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

type Tested = { testing: true } | { testing: false; milliseconds: number; problem: null } | { testing: false; problem: api.Problem };

const move = <T,>(list: T[], from: number, to: number) => list.toSpliced(from, 1).toSpliced(to, 0, list[from]!);

/**
 * The stops between this device and the server. Stops are reordered by dragging their
 * handle or with the arrow keys on it, and each can be tested on its own: the test
 * reaches every stop up to it, as the route stands in the form.
 */
export function RouteEditor({ host, hosts, setRoute }: {
  host: api.Host;
  hosts: api.Host[];
  setRoute: (change: (route: api.Stop[]) => api.Stop[]) => void;
}) {
  const [tests, setTests] = useState<Record<number, Tested>>({});
  const [dragging, setDragging] = useState<number | null>(null);
  const [asking, setAsking] = useState<{ index: number; problem: api.Problem } | null>(null);
  const rows = useRef<(HTMLDivElement | null)[]>([]);
  const names = hops(host, hosts).map((h) => h.name);

  // A result is only true of the route it was measured on.
  const shape = JSON.stringify(host.route);
  useEffect(() => setTests({}), [shape]);

  async function test(index: number) {
    setTests((t) => ({ ...t, [index]: { testing: true } }));
    let milliseconds = 0;
    try {
      await api.testStops(host, index + 1, (step) => { if (step.stop === index) milliseconds = step.milliseconds; });
      setTests((t) => ({ ...t, [index]: { testing: false, milliseconds, problem: null } }));
    } catch (e) {
      const problem = api.asProblem(e);
      setTests((t) => ({ ...t, [index]: { testing: false, problem } }));
      if (problem.needs) setAsking({ index, problem });
    }
  }

  function drag(e: ReactPointerEvent, from: number) {
    if (e.button !== 0) return;
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    let at = from;
    setDragging(at);
    const over = (y: number) => {
      const middles = rows.current.slice(0, host.route.length).map((r) => (r ? r.getBoundingClientRect() : null));
      let to = middles.findIndex((box) => box && y < box.top + box.height / 2);
      if (to < 0) to = middles.length - 1;
      if (to !== at) {
        const was = at;
        setRoute((r) => move(r, was, to));
        at = to;
        setDragging(to);
      }
    };
    const onMove = (m: PointerEvent) => over(m.clientY);
    const onUp = () => {
      handle.removeEventListener("pointermove", onMove);
      handle.removeEventListener("pointerup", onUp);
      handle.removeEventListener("pointercancel", onUp);
      setDragging(null);
    };
    handle.addEventListener("pointermove", onMove);
    handle.addEventListener("pointerup", onUp);
    handle.addEventListener("pointercancel", onUp);
  }

  const answered = () => {
    const index = asking?.index;
    setAsking(null);
    if (index !== undefined) void test(index);
  };

  return (
    <fieldset className="route-editor">
      <legend>Route</legend>
      <p className="quiet route-summary" aria-label="Route in order">
        {["This device", ...names].join("  →  ")}
      </p>
      {host.route.length === 0 && <p className="quiet">Direct. Add a stop if something sits between you and the server.</p>}
      {host.route.map((stop, i) => {
        const tested = tests[i];
        const label = kinds.find(([type]) => type === stop.type)![1];
        return (
          <div key={i} ref={(r) => { rows.current[i] = r; }} className={`stop-row route-stop ${dragging === i ? "dragging" : ""}`}>
            <div className="stop-head">
              <button
                type="button"
                className="grip"
                aria-label={`Move stop ${i + 1}, ${names[i]}. Drag, or use the up and down arrow keys`}
                title="Drag to reorder"
                onPointerDown={(e) => drag(e, i)}
                onKeyDown={(e) => {
                  const to = e.key === "ArrowUp" ? i - 1 : e.key === "ArrowDown" ? i + 1 : -1;
                  if (to < 0 || to >= host.route.length) return;
                  e.preventDefault();
                  setRoute((r) => move(r, i, to));
                  requestAnimationFrame(() => rows.current[to]?.querySelector<HTMLButtonElement>(".grip")?.focus());
                }}
              >
                <Icon name="grip" />
              </button>
              <b>{i + 1}. {label}</b>
              <span className="grow" />
              <span className={`stop-result ${tested && !tested.testing && tested.problem ? "bad" : ""}`} role="status">
                {tested?.testing ? "Testing…" : tested && (tested.problem ? tested.problem.title : `Reached in ${tested.milliseconds} ms`)}
              </span>
              <button type="button" className="bare" disabled={tested?.testing} onClick={() => void test(i)}>
                Test{i > 0 ? ` up to here` : ""}
              </button>
              <IconButton icon="close" label={`Remove stop ${i + 1}`} onClick={() => setRoute((r) => r.toSpliced(i, 1))} />
            </div>
            <div className="fields">
              <StopFields stop={stop} hosts={hosts} change={(s) => setRoute((r) => r.with(i, s))} />
            </div>
          </div>
        );
      })}
      <div className="add-stops">
        {kinds.map(([type, label]) => (
          <button
            key={type}
            type="button"
            disabled={type === "jump" && hosts.length === 0}
            title={type === "jump" && hosts.length === 0 ? "Add the jump host first" : undefined}
            onClick={() => setRoute((r) => [...r, newStop[type](hosts)])}
          >
            {label}
          </button>
        ))}
      </div>
      {asking?.problem.needs?.type === "trust" && (
        <TrustDialog
          need={asking.problem.needs}
          name={names[asking.problem.stop ?? asking.index] ?? host.name}
          onClose={() => setAsking(null)}
          onTrust={() => void api.trustServer(asking.problem.needs as api.TrustNeed).then(answered, () => setAsking(null))}
        />
      )}
      {asking?.problem.needs?.type === "secret" && (
        <SecretDialog
          need={asking.problem.needs}
          onClose={() => setAsking(null)}
          onDone={(value) => void api.rememberSecret((asking.problem.needs as api.SecretNeed).key, value).then(answered)}
        />
      )}
    </fieldset>
  );
}
