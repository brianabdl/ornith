import type { Group, Host, Problem } from "./api";
import { Icon } from "./icons";
import { hops, RouteLine, via } from "./route";

export interface Result {
  milliseconds: number[];
  problem: Problem | null;
  testing: boolean;
}

export const groups: { id: Group; name: string }[] = [
  { id: "production", name: "Production" },
  { id: "staging", name: "Staging" },
  { id: "other", name: "Other" },
];

const total = (r?: Result) => r?.milliseconds.reduce((a, b) => a + b, 0) ?? 0;

export function HostList({ hosts, results, open, selected, onSelect, onConnect }: {
  hosts: Host[];
  results: Record<string, Result>;
  open: Set<string>;
  selected: string | null;
  onSelect: (id: string) => void;
  onConnect: (host: Host) => void;
}) {
  return (
    <div className="host-list">
      <div className="host-row head" aria-hidden="true"><span>Name</span><span>Route</span><span>Connects in</span></div>
      {groups.map((group) => {
        const members = hosts.filter((h) => h.group === group.id);
        if (members.length === 0) return null;
        return (
          <section key={group.id}>
            <h2 className={`dot ${group.id}`}>{group.name}<span className="quiet">{members.length}</span></h2>
            {members.map((host) => {
              const result = results[host.id];
              const failed = !!result?.problem;
              return (
                <button
                  key={host.id}
                  type="button"
                  className="host-row"
                  aria-pressed={host.id === selected}
                  onClick={() => onSelect(host.id)}
                  onDoubleClick={() => onConnect(host)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      onConnect(host);
                    }
                  }}
                >
                  <span className="who"><b>{host.name}</b><code>{host.user && `${host.user}@`}{host.address}</code></span>
                  <span className="how"><RouteLine host={host} hosts={hosts} failed={failed} />{via(host, hosts)}</span>
                  <span className={failed ? "bad" : "quiet"}>
                    {open.has(host.id) ? <b className="live">Open now</b> : failed ? "Failed" : result && !result.testing ? `${total(result)} ms` : ""}
                  </span>
                </button>
              );
            })}
          </section>
        );
      })}
    </div>
  );
}

const signIns = { automatic: "SSH agent or usual keys", password: "Password" };

export function HostDetails({ host, hosts, result, onConnect, onTest, onEdit, onDelete }: {
  host: Host;
  hosts: Host[];
  result?: Result;
  onConnect: () => void;
  onTest: () => void;
  onEdit: () => void;
  onDelete: () => void;
}) {
  const path = hops(host, hosts);
  const longest = Math.max(1, ...(result?.milliseconds ?? []));
  const failedAt = result?.problem?.stop;
  return (
    <aside className="details" aria-label={host.name}>
      <header>
        <h2>{host.name}</h2>
        <code>{host.user && `${host.user}@`}{host.address}{host.port !== 22 && `:${host.port}`}</code>
      </header>
      <button type="button" className="main big" onClick={onConnect}><Icon name="terminal" size={14} />Connect</button>
      <section>
        <div className="split"><h3>Route</h3>{total(result) > 0 && !result?.problem && <span className="quiet">{total(result)} ms</span>}</div>
        <ol className="path">
          <li className="device"><b>This device</b></li>
          {path.map((h, i) => {
            const took = result?.milliseconds[i];
            const state = failedAt === i ? "failed" : h.outside ? "outside" : "own";
            return (
              <li key={i} className={state}>
                <span className="split">
                  <b>{h.name}</b>
                  <span className="quiet">{failedAt === i ? "Failed" : took !== undefined ? `${took} ms` : ""}</span>
                </span>
                {took !== undefined && <i className="bar" style={{ width: `${Math.max(3, (took / longest) * 100)}%` }} />}
              </li>
            );
          })}
        </ol>
        {result?.problem && (
          <div className="problem" role="alert"><b>{result.problem.title}</b><p>{result.problem.help}</p></div>
        )}
        <div className="actions start">
          <button type="button" disabled={result?.testing} onClick={onTest}>{result?.testing ? "Testing route" : "Test route"}</button>
          <button type="button" className="bare" onClick={onEdit}>Edit host</button>
        </div>
      </section>
      <dl>
        <dt>Signs in with</dt>
        <dd>{host.signIn.type === "key" ? host.signIn.path : signIns[host.signIn.type]}</dd>
        {host.onConnect && <><dt>Then runs</dt><dd><code>{host.onConnect}</code></dd></>}
      </dl>
      <button type="button" className="bare bad delete" onClick={onDelete}>Delete host</button>
    </aside>
  );
}
