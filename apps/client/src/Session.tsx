import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "./api";
import { PasteDialog, SecretDialog, TrustDialog } from "./dialogs";
import { Files } from "./Files";
import type { Result } from "./Hosts";
import { Icon, IconButton } from "./icons";
import { hops } from "./route";

const theme = {
  background: "#111113", foreground: "#F4F4F6", cursor: "#FFA23E", cursorAccent: "#111113",
  selectionBackground: "#5EB5FF55", black: "#37373B", red: "#FF7A70", green: "#52D67C", yellow: "#FFD65C",
  blue: "#5EB5FF", magenta: "#D79BFF", cyan: "#6FD9E8", white: "#C2C2C8", brightBlack: "#A3A3AB",
  brightRed: "#FF9C94", brightGreen: "#84E5A1", brightYellow: "#FFE48F", brightBlue: "#94CEFF",
  brightMagenta: "#E6BEFF", brightCyan: "#9FE7F1", brightWhite: "#F4F4F6",
};

type State = "connecting" | "live" | "ended" | "failed";

/** Keys the app keeps for itself while a terminal has focus. Everything else goes to the shell. */
function appKey(e: KeyboardEvent) {
  return (e.ctrlKey && e.shiftKey && ["KeyK", "KeyW", "KeyD"].includes(e.code)) || (e.ctrlKey && e.code === "Tab");
}

const found = {
  // Dark enough that the matched text stays readable.
  matchBackground: "#23506F", matchBorder: "#5EB5FF", matchOverviewRuler: "#5EB5FF",
  activeMatchBackground: "#8F5414", activeMatchBorder: "#FFA23E", activeMatchColorOverviewRuler: "#FFA23E",
};

export function Session({ host, hosts, visible, focused = true, alone = true, onResult, onState, onClose, onPaster, onFocus }: {
  host: api.Host;
  hosts: api.Host[];
  visible: boolean;
  /** Takes the keyboard when its tab is shown. */
  focused?: boolean;
  /** False when it shares its tab with another session. */
  alone?: boolean;
  onResult: (result: Result) => void;
  onState: (live: boolean) => void;
  onClose: () => void;
  /** Receives this session's paste, so snippets go through the same checks as the clipboard. */
  onPaster: (paste: (text: string) => void) => void;
  /** Called when this session's terminal takes the keyboard, so the app knows where a snippet goes. */
  onFocus?: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal>(null);
  const fit = useRef<FitAddon>(null);
  const live = useRef("");
  const [state, setState] = useState<State>("connecting");
  const [took, setTook] = useState<number[]>([]);
  const [problem, setProblem] = useState<api.Problem | null>(null);
  const [pasting, setPasting] = useState<string | null>(null);
  const [forwards, setForwards] = useState<api.Forwarding[]>([]);
  const [files, setFiles] = useState(false);
  const search = useRef<SearchAddon>(null);
  const [searching, setSearching] = useState(false);
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<{ index: number; count: number } | null>(null);
  const guarded = useRef(false);
  guarded.current = host.group === "production";
  const report = useRef({ onResult, onState, onClose, onPaster, onFocus });
  report.current = { onResult, onState, onClose, onPaster, onFocus };

  const connect = useCallback(async () => {
    const t = term.current!;
    const id = crypto.randomUUID();
    const mine = () => live.current === id;
    live.current = id;
    const steps: number[] = [];
    // After a dropped session, leave full-screen and mouse modes and start on a new line.
    if (t.buffer.normal.length > t.rows || t.buffer.normal.cursorY > 0 || t.buffer.normal.cursorX > 0) {
      t.write("\x1b[?1049l\x1b[?1000;1002;1003;1006;2004l\x1b[0m\x1b[?25h\r\n");
    }
    setState("connecting");
    setProblem(null);
    setTook([]);
    try {
      const started = await api.openSession(id, host, t.cols, t.rows, {
        step: ({ stop, milliseconds }) => {
          steps[stop] = milliseconds;
          if (mine()) setTook([...steps]);
        },
        output: (bytes) => t.write(bytes, () => void api.drawn(id, bytes.length)),
        ended: (code) => {
          if (!mine()) return;
          live.current = "";
          report.current.onState(false);
          if (code === 0) return report.current.onClose();
          setState("ended");
          setProblem({
            title: code === null ? "The connection dropped" : `The shell ended with code ${code}`,
            help: "", stop: null, needs: null,
          });
        },
      });
      if (!mine()) return;
      setForwards(started);
      setState("live");
      report.current.onState(true);
      report.current.onResult({ milliseconds: steps, problem: null, testing: false });
      // The window may have changed size while connecting.
      void api.resize(id, t.cols, t.rows);
      t.focus();
    } catch (e) {
      if (!mine()) return;
      live.current = "";
      const p = api.asProblem(e);
      setProblem(p);
      setState("failed");
      if (!p.needs) report.current.onResult({ milliseconds: steps, problem: p, testing: false });
    }
  }, [host.id]);

  useEffect(() => {
    const t = new Terminal({
      theme, allowProposedApi: true, cursorBlink: true, scrollback: 10_000, lineHeight: 1.25, fontSize: 14,
      fontFamily: "'Spline Sans Mono', monospace", fontWeightBold: "600", macOptionIsMeta: true,
    });
    const f = new FitAddon();
    t.loadAddon(f);
    t.loadAddon(new Unicode11Addon());
    const s = new SearchAddon({ highlightLimit: 1000 });
    t.loadAddon(s);
    s.onDidChangeResults(({ resultIndex, resultCount }) => setMatches({ index: resultIndex, count: resultCount }));
    search.current = s;
    t.unicode.activeVersion = "11";
    term.current = t;
    fit.current = f;
    let stopped = false;

    // Every way of pasting ends here. Several lines into a production host ask first,
    // because each line break runs the command before it.
    const paste = (text: string) => {
      if (guarded.current && text.replace(/\r?\n$/, "").search(/\r|\n/) >= 0) setPasting(text);
      else t.paste(text);
    };
    // Middle click and the context menu paste without a key press.
    const onPaste = (e: ClipboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const text = e.clipboardData?.getData("text/plain");
      if (text) paste(text);
    };
    report.current.onPaster((text) => { paste(text); t.focus(); });
    box.current!.addEventListener("paste", onPaste, true);
    const pasteTarget = box.current!;

    t.attachCustomKeyEventHandler((e) => {
      if (appKey(e)) return false;
      if (e.ctrlKey && e.shiftKey && e.code === "KeyF") {
        if (e.type === "keydown") setSearching(true);
        e.preventDefault();
        return false;
      }
      const copyPaste = navigator.platform.startsWith("Mac") ? e.metaKey : e.ctrlKey && e.shiftKey;
      if (!copyPaste || !["KeyC", "KeyV"].includes(e.code)) return true;
      e.preventDefault();
      if (e.type === "keydown") {
        if (e.code === "KeyV") void readText().then(paste, () => {});
        else if (t.hasSelection()) void writeText(t.getSelection());
      }
      return false;
    });
    t.textarea?.addEventListener("focus", () => report.current.onFocus?.());
    t.onData((text) => live.current && void api.typeText(live.current, text));
    t.onResize(({ cols, rows }) => live.current && void api.resize(live.current, cols, rows));

    // Measure letters only after the font is ready, or every column would be off.
    const fonts = Promise.all(["400", "600"].map((w) => document.fonts.load(`${w} 14px 'Spline Sans Mono'`)));
    const watch = new ResizeObserver(() => box.current?.offsetWidth && f.fit());
    void fonts.finally(() => {
      if (stopped) return;
      t.open(box.current!);
      try {
        const gl = new WebglAddon();
        gl.onContextLoss(() => gl.dispose());
        t.loadAddon(gl);
      } catch {
        // No WebGL here. The slower built-in drawing still works.
      }
      f.fit();
      watch.observe(box.current!);
      void connect();
    });

    return () => {
      stopped = true;
      pasteTarget.removeEventListener("paste", onPaste, true);
      watch.disconnect();
      if (live.current) void api.closeSession(live.current);
      live.current = "";
      t.dispose();
    };
  }, [connect]);

  useEffect(() => {
    if (visible && focused) term.current?.focus();
  }, [visible, focused]);

  const path = hops(host, hosts);
  const needs = problem?.needs;
  const cancel = () => setProblem((p) => p && { ...p, needs: null });

  return (
    <div className="session" hidden={!visible}>
      <div className="session-body">
      <div className={`screen ${host.group}`}>
        <div ref={box} className="terminal" />
        {searching && (
          <form className="search" role="search" onSubmit={(e) => e.preventDefault()}>
            <input
              autoFocus
              aria-label="Find in output"
              placeholder="Find"
              value={query}
              spellCheck={false}
              onChange={(e) => {
                setQuery(e.target.value);
                if (e.target.value) search.current?.findNext(e.target.value, { incremental: true, decorations: found });
                else { search.current?.clearDecorations(); setMatches(null); }
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && query) {
                  e.preventDefault();
                  if (e.shiftKey) search.current?.findPrevious(query, { decorations: found });
                  else search.current?.findNext(query, { decorations: found });
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  search.current?.clearDecorations();
                  setSearching(false);
                  term.current?.focus();
                }
              }}
            />
            <span className="quiet search-count" role="status">
              {query && matches && (matches.count === 0 ? "No match" : matches.index < 0 ? `Over ${matches.count}` : `${matches.index + 1} of ${matches.count}`)}
            </span>
            <IconButton icon="up" label="Previous match (Shift+Enter)" onClick={() => query && search.current?.findPrevious(query, { decorations: found })} />
            <IconButton icon="close" label="Close find (Escape)" onClick={() => { search.current?.clearDecorations(); setSearching(false); term.current?.focus(); }} />
          </form>
        )}
        {state === "connecting" && (
          <div className="overlay" role="status">
            <h2>Connecting to {host.name}</h2>
            <ol className="path">
              <li className="device"><b>This device</b></li>
              {path.map((h, i) => (
                <li key={i} className={took[i] === undefined ? "waiting" : h.outside ? "outside" : "own"}>
                  <span className="split"><b>{h.name}</b><span className="quiet">{took[i] !== undefined && `${took[i]} ms`}</span></span>
                </li>
              ))}
            </ol>
            <button type="button" onClick={onClose}>Cancel</button>
          </div>
        )}
        {state === "failed" && problem && !needs && (
          <div className="overlay" role="alert">
            <span className="bad"><Icon name="alert" size={24} /></span>
            <h2>{problem.title}</h2>
            <p>{problem.help}</p>
            <div className="actions"><button type="button" className="bare" onClick={onClose}>Close</button><button type="button" className="main" autoFocus onClick={connect}>Try again</button></div>
          </div>
        )}
        {state === "ended" && problem && (
          <div className="ended" role="alert"><b>{problem.title}</b><button type="button" className="bare" onClick={onClose}>{alone ? "Close tab" : "Close pane"}</button><button type="button" className="main" autoFocus onClick={connect}>Reconnect</button></div>
        )}
      </div>
      {files && state === "live" && (
        <Files session={live.current} production={host.group === "production"} onClose={() => { setFiles(false); term.current?.focus(); }} />
      )}
      </div>
      <footer className="route-bar" aria-label="Route">
        <span><Icon name="device" size={14} /><b>This device</b></span>
        {path.map((h, i) => (
          <span key={i} className={h.outside ? "outside" : "own"}>
            <i className="line" /><Icon name={h.icon} size={14} /><b>{h.name}</b>{took[i] !== undefined && <span className="quiet">{took[i]} ms</span>}
          </span>
        ))}
        {state === "live" && forwards.map((f, i) => (
          <span key={i} className={`forward ${f.problem ? "bad" : ""}`} title={f.problem ?? undefined}>
            <Icon name="proxy" size={14} />
            {f.problem ?? (f.kind === "socks" ? `SOCKS on ${f.listening}` : f.kind === "local" ? `${f.listening} → ${f.to}` : `server ${f.listening} → ${f.to}`)}
          </span>
        ))}
        {host.group === "production" && <span className="env dot production">Production</span>}
        {state === "live" && (
          <button type="button" className={`files-toggle ${files ? "on" : ""}`} aria-pressed={files} onClick={() => setFiles((f) => !f)}>
            <Icon name="folder" size={14} />Files
          </button>
        )}
      </footer>
      {visible && pasting !== null && (
        <PasteDialog
          text={pasting}
          name={host.name}
          onClose={() => { setPasting(null); term.current?.focus(); }}
          onPaste={() => { term.current?.paste(pasting); setPasting(null); term.current?.focus(); }}
        />
      )}
      {visible && needs?.type === "secret" && (
        <SecretDialog need={needs} onClose={onClose} onDone={(value) => void api.rememberSecret(needs.key, value).then(connect)} />
      )}
      {visible && needs?.type === "trust" && (
        <TrustDialog
          need={needs}
          name={path[problem?.stop ?? path.length - 1]?.name ?? host.name}
          onClose={onClose}
          onTrust={() => void api.trustServer(needs).then(connect, (e) => { cancel(); setProblem(api.asProblem(e)); })}
        />
      )}
    </div>
  );
}
