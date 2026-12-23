import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "./api";
import { Dialog, SecretDialog, TrustDialog } from "./dialogs";
import { HostForm } from "./HostForm";
import { HostDetails, HostList, type Result } from "./Hosts";
import { Bird, Icon, IconButton, Keys } from "./icons";
import { Palette } from "./Palette";
import { hops } from "./route";
import { Session } from "./Session";
import { Snippets } from "./Snippets";

interface Tab {
  id: string;
  /** Kept as it was when the tab opened, so editing a host does not disturb its session. */
  host: api.Host;
  live: boolean;
}

export function App() {
  const [hosts, setHosts] = useState<api.Host[] | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [results, setResults] = useState<Record<string, Result>>({});
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [form, setForm] = useState<{ host: api.Host | null } | null>(null);
  const [deleting, setDeleting] = useState<api.Host | null>(null);
  const [snippets, setSnippets] = useState<api.Snippet[]>([]);
  const [managing, setManaging] = useState(false);
  const pasters = useRef(new Map<string, (text: string) => void>());
  const loadSnippets = useCallback(async () => {
    const all = await api.listSnippets();
    setSnippets(all.sort((a, b) => a.name.localeCompare(b.name)));
  }, []);
  useEffect(() => void loadSnippets(), [loadSnippets]);
  const [palette, setPalette] = useState(false);
  const [notice, setNotice] = useState<string[]>([]);

  const load = useCallback(async () => {
    const all = await api.listHosts();
    setHosts(all.sort((a, b) => a.name.localeCompare(b.name)));
  }, []);
  useEffect(() => void load(), [load]);

  const setResult = (id: string, result: Result) => setResults((r) => ({ ...r, [id]: result }));

  const connect = (host: api.Host) => {
    const id = crypto.randomUUID();
    setPalette(false);
    setTabs((t) => [...t, { id, host, live: false }]);
    setActive(id);
  };
  const close = useCallback((id: string) => {
    setTabs((t) => {
      const left = t.filter((x) => x.id !== id);
      pasters.current.delete(id);
      setActive((a) => (a === id ? left.at(-1)?.id ?? null : a));
      return left;
    });
  }, []);

  async function test(host: api.Host) {
    const milliseconds: number[] = [];
    setResult(host.id, { milliseconds: [], problem: null, testing: true });
    try {
      await api.testRoute(host, (step) => {
        milliseconds[step.stop] = step.milliseconds;
        setResult(host.id, { milliseconds: [...milliseconds], problem: null, testing: true });
      });
      setResult(host.id, { milliseconds, problem: null, testing: false });
    } catch (e) {
      setResult(host.id, { milliseconds, problem: api.asProblem(e), testing: false });
    }
  }

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const command = e.ctrlKey || e.metaKey;
      // In a terminal, plain Ctrl+K belongs to the shell.
      if (command && e.code === "KeyK" && (e.shiftKey || e.metaKey || !active)) {
        e.preventDefault();
        setPalette(true);
      } else if (e.ctrlKey && e.shiftKey && e.code === "KeyW" && active) {
        e.preventDefault();
        close(active);
      } else if (e.ctrlKey && e.code === "Tab" && tabs.length) {
        e.preventDefault();
        const order = [null, ...tabs.map((t) => t.id)];
        const step = e.shiftKey ? order.length - 1 : 1;
        setActive(order[(order.indexOf(active) + step) % order.length] ?? null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [active, tabs, close]);

  if (!hosts) return null;
  const chosen = hosts.find((h) => h.id === selected) ?? hosts[0] ?? null;
  const tested = chosen && results[chosen.id]?.problem;
  const answered = () => chosen && void test(chosen);
  const dismiss = () => {
    if (chosen && tested) setResult(chosen.id, { milliseconds: [], problem: { ...tested, needs: null }, testing: false });
  };

  async function importHosts() {
    try {
      const { added, notes } = await api.importSshConfig();
      setNotice([added ? `Added ${added} ${added === 1 ? "host" : "hosts"} from your SSH config.` : "There was nothing new to import.", ...notes]);
      await load();
    } catch (e) {
      setNotice([api.asProblem(e).title]);
    }
  }

  return (
    <>
      {active === null && (
        <div className="home">
          <nav aria-label="Main">
            <div className="brand"><Bird size={26} />Ornith</div>
            <button type="button" className="find" onClick={() => setPalette(true)}>
              <Icon name="search" size={14} /><span>Find or connect</span><Keys>Ctrl K</Keys>
            </button>
            <span className="place" aria-current="page"><Icon name="hosts" size={15} />Hosts<span className="quiet">{hosts.length}</span></span>
            {tabs.length > 0 && <h2>Open sessions</h2>}
            {tabs.map((t) => (
              <button key={t.id} type="button" className={`open dot ${t.host.group}`} onClick={() => setActive(t.id)}>
                {t.host.name}{!t.live && <span className="quiet">Not connected</span>}
              </button>
            ))}
          </nav>
          <main>
            <header>
              <h1>Hosts</h1>
              <button type="button" className="bare" onClick={() => void importHosts()}>Import SSH config</button>
              <button type="button" onClick={() => setForm({ host: null })}><Icon name="plus" size={14} />Add host</button>
            </header>
            {notice.length > 0 && (
              <div className="notice" role="status"><div>{notice.map((n) => <p key={n}>{n}</p>)}</div><IconButton icon="close" label="Dismiss" onClick={() => setNotice([])} /></div>
            )}
            {hosts.length ? (
              <HostList hosts={hosts} results={results} open={new Set(tabs.filter((t) => t.live).map((t) => t.host.id))} selected={chosen?.id ?? null} onSelect={setSelected} onConnect={connect} />
            ) : (
              <div className="welcome">
                <Bird size={72} />
                <h2>Add your first server</h2>
                <p>Type its address, or bring in the hosts you already have in your SSH config. Ornith reads that file and never changes it.</p>
                <div className="actions"><button type="button" onClick={() => void importHosts()}>Import SSH config</button><button type="button" className="main" onClick={() => setForm({ host: null })}>Add host</button></div>
              </div>
            )}
          </main>
          {chosen && (
            <HostDetails host={chosen} hosts={hosts} result={results[chosen.id]} onConnect={() => connect(chosen)} onTest={() => void test(chosen)} onEdit={() => setForm({ host: chosen })} onDelete={() => setDeleting(chosen)} />
          )}
        </div>
      )}

      <div className="work" hidden={active === null}>
        <div className="tabs">
          <button type="button" className="home-button" aria-label="Hosts" title="Hosts" onClick={() => setActive(null)}><Bird size={24} /></button>
          {tabs.map((t) => (
            <div key={t.id} className={t.id === active ? "tab current" : "tab"}>
              <button type="button" className={`dot ${t.host.group}`} aria-pressed={t.id === active} onClick={() => setActive(t.id)}>{t.host.name}</button>
              <IconButton icon="close" label={`Close ${t.host.name}`} onClick={() => close(t.id)} />
            </div>
          ))}
          <IconButton icon="plus" label="New session (Ctrl+Shift+K)" onClick={() => setPalette(true)} />
        </div>
        {tabs.map((t) => (
          <Session
            key={t.id}
            host={t.host}
            hosts={hosts}
            visible={t.id === active}
            onResult={(r) => setResult(t.host.id, r)}
            onState={(live) => setTabs((all) => all.map((x) => (x.id === t.id ? { ...x, live } : x)))}
            onClose={() => close(t.id)}
            onPaster={(paste) => pasters.current.set(t.id, paste)}
          />
        ))}
      </div>

      {palette && <Palette hosts={hosts} snippets={snippets} onPaste={active ? (sn) => { setPalette(false); pasters.current.get(active)?.(sn.command); } : null} onSnippets={() => { setPalette(false); setManaging(true); }} onConnect={connect} onAdd={(draft) => { setPalette(false); setActive(null); setForm({ host: draft ?? null }); }} onClose={() => setPalette(false)} />}
      {form && <HostForm host={form.host} hosts={hosts} onClose={() => setForm(null)} onSaved={(h) => { setForm(null); setSelected(h.id); setResults(({ [h.id]: _, ...rest }) => rest); void load(); }} />}
      {managing && <Snippets snippets={snippets} onChanged={loadSnippets} onClose={() => setManaging(false)} />}
      {deleting && (
        <Dialog label={`Delete ${deleting.name}?`} onClose={() => setDeleting(null)}>
          <div className="dialog-body">
            <h2 className="dialog-title">Delete {deleting.name}?</h2>
            <p>This removes it from Ornith. Nothing changes on the server.</p>
            <div className="actions">
              <button type="button" className="bare" data-focus onClick={() => setDeleting(null)}>Cancel</button>
              <button type="button" className="risky" onClick={() => void api.deleteHost(deleting.id).then(load, (e) => setNotice([api.asProblem(e).title])).finally(() => setDeleting(null))}>Delete host</button>
            </div>
          </div>
        </Dialog>
      )}
      {active === null && chosen && tested?.needs?.type === "secret" && (
        <SecretDialog need={tested.needs} onClose={dismiss} onDone={(value) => void api.rememberSecret((tested.needs as api.SecretNeed).key, value).then(answered)} />
      )}
      {active === null && chosen && tested?.needs?.type === "trust" && (
        <TrustDialog need={tested.needs} name={hops(chosen, hosts)[tested.stop ?? 0]?.name ?? chosen.name} onClose={dismiss} onTrust={() => void api.trustServer(tested.needs as api.TrustNeed).then(answered, (e) => setNotice([api.asProblem(e).title]))} />
      )}
    </>
  );
}
