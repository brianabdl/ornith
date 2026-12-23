import { open, save } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import * as api from "./api";
import { Dialog } from "./dialogs";
import { Icon, IconButton } from "./icons";

const size = (bytes: number) => {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let n = bytes;
  let u = 0;
  while (n >= 1000 && u < units.length - 1) { n /= 1000; u++; }
  return `${u === 0 ? n : n.toFixed(n < 10 ? 1 : 0)} ${units[u]}`;
};
const date = (seconds: number | null) =>
  seconds === null ? "" : new Date(seconds * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
const parent = (path: string) => (path === "/" ? "/" : path.replace(/\/[^/]*\/?$/, "") || "/");

interface Transfer {
  id: number;
  name: string;
  direction: "up" | "down";
  done: number;
  total: number;
  problem: string | null;
  finished: boolean;
}

type Asking =
  | { type: "folder" }
  | { type: "rename"; entry: api.FileEntry }
  | { type: "delete"; entry: api.FileEntry };

let nextTransfer = 0;

/** The files on the server of one session, beside its terminal. */
export function Files({ session, production, onClose }: { session: string; production: boolean; onClose: () => void }) {
  const [listing, setListing] = useState<api.Listing | null>(null);
  const [problem, setProblem] = useState<api.Problem | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [asking, setAsking] = useState<Asking | null>(null);
  const [transfers, setTransfers] = useState<Transfer[]>([]);

  const go = useCallback(async (path: string) => {
    try {
      const next = await api.listFiles(session, path);
      setListing(next);
      setSelected(null);
      setProblem(null);
    } catch (e) {
      setProblem(api.asProblem(e));
    }
  }, [session]);
  useEffect(() => void go(""), [go]);

  const here = listing?.path ?? "";
  const refresh = () => go(here);
  const change = (id: number, part: Partial<Transfer>) =>
    setTransfers((all) => all.map((t) => (t.id === id ? { ...t, ...part } : t)));

  async function transfer(name: string, direction: Transfer["direction"], work: (progress: (p: api.Transferred) => void) => Promise<unknown>) {
    const id = nextTransfer++;
    setTransfers((all) => [...all.filter((t) => !t.finished || t.problem), { id, name, direction, done: 0, total: 0, problem: null, finished: false }]);
    try {
      await work((p) => change(id, p));
      change(id, { finished: true });
    } catch (e) {
      change(id, { finished: true, problem: api.asProblem(e).title });
    }
  }

  async function upload() {
    const picked = await open({ multiple: true, directory: false, title: `Upload to ${here}` });
    if (!picked) return;
    const folder = here;
    await Promise.all(picked.map((local) => {
      const name = local.split(/[\\/]/).pop() ?? local;
      return transfer(name, "up", (progress) => api.uploadFile(session, local, folder, progress));
    }));
    if (folder === here) void go(folder);
  }

  async function download(entry: api.FileEntry) {
    const local = await save({ defaultPath: entry.name, title: `Save ${entry.name}` });
    if (!local) return;
    await transfer(entry.name, "down", (progress) => api.downloadFile(session, api.joinPath(here, entry.name), local, progress));
  }

  const chosen = listing?.entries.find((e) => e.name === selected) ?? null;

  return (
    <aside className="files" aria-label="Files" data-session={session}>
      <header className="files-head">
        <IconButton icon="up" label="Up one folder" onClick={() => void go(parent(here))} />
        <form className="files-path" onSubmit={(e) => { e.preventDefault(); void go(new FormData(e.currentTarget).get("path") as string); }}>
          <input key={here} name="path" className="mono" aria-label="Folder" defaultValue={here} spellCheck={false} />
        </form>
        <IconButton icon="refresh" label="Refresh" onClick={() => void refresh()} />
        <IconButton icon="close" label="Close files" onClick={onClose} />
      </header>
      <div className="files-tools">
        <button type="button" onClick={() => void upload()}><Icon name="upload" />Upload</button>
        <button type="button" onClick={() => setAsking({ type: "folder" })}><Icon name="folder" />New folder</button>
        <span className="grow" />
        <IconButton icon="download" label={chosen ? `Download ${chosen.name}` : "Download"} onClick={() => chosen?.kind === "file" && void download(chosen)} />
        <IconButton icon="rename" label={chosen ? `Rename ${chosen.name}` : "Rename"} onClick={() => chosen && setAsking({ type: "rename", entry: chosen })} />
        <IconButton icon="trash" label={chosen ? `Delete ${chosen.name}` : "Delete"} onClick={() => chosen && setAsking({ type: "delete", entry: chosen })} />
      </div>
      {problem && <p className="files-problem" role="alert"><b>{problem.title}</b> {problem.help}</p>}
      <ul className="files-list" role="listbox" aria-label={`Files in ${here}`}>
        {listing?.entries.length === 0 && <li className="quiet empty">This folder is empty.</li>}
        {listing?.entries.map((entry) => (
          <li key={entry.name} role="option" aria-selected={entry.name === selected}>
            <button
              type="button"
              className="file-row"
              onClick={() => setSelected(entry.name)}
              onDoubleClick={() => (entry.kind === "folder" || entry.kind === "link" ? void go(api.joinPath(here, entry.name)) : void download(entry))}
              onKeyDown={(e) => {
                if (e.key === "Enter" && (entry.kind === "folder" || entry.kind === "link")) void go(api.joinPath(here, entry.name));
                if (e.key === "Delete") setAsking({ type: "delete", entry });
                if (e.key === "F2") setAsking({ type: "rename", entry });
              }}
            >
              <Icon name={entry.kind === "folder" ? "folder" : "file"} />
              <span className="file-name">{entry.name}</span>
              <span className="quiet">{entry.kind === "file" ? size(entry.size) : ""}</span>
              <span className="quiet file-date">{date(entry.modified)}</span>
            </button>
          </li>
        ))}
      </ul>
      {transfers.length > 0 && (
        <ul className="transfers" aria-label="Transfers">
          {transfers.map((t) => (
            <li key={t.id} className={t.problem ? "bad" : ""}>
              <Icon name={t.direction === "up" ? "upload" : "download"} size={14} />
              <span className="file-name">{t.name}</span>
              <span className="quiet">
                {t.problem ?? (t.finished ? "Done" : t.total ? `${Math.floor((t.done / t.total) * 100)}%` : "Starting")}
              </span>
              <progress max={t.total || 1} value={t.finished && !t.problem ? t.total || 1 : t.done} />
            </li>
          ))}
        </ul>
      )}
      {asking && (
        <AskDialog
          asking={asking}
          here={here}
          production={production}
          onClose={() => setAsking(null)}
          onDone={() => { setAsking(null); void refresh(); }}
          run={async (work) => {
            try {
              await work(session);
              return null;
            } catch (e) {
              return api.asProblem(e).title;
            }
          }}
        />
      )}
    </aside>
  );
}

function AskDialog({ asking, here, production, run, onDone, onClose }: {
  asking: Asking;
  here: string;
  production: boolean;
  run: (work: (session: string) => Promise<void>) => Promise<string | null>;
  onDone: () => void;
  onClose: () => void;
}) {
  const [name, setName] = useState(asking.type === "rename" ? asking.entry.name : "");
  const [error, setError] = useState("");
  const submit = async () => {
    const work = (session: string) => {
      if (asking.type === "folder") return api.makeFolder(session, api.joinPath(here, name.trim()));
      if (asking.type === "rename") return api.renameFile(session, api.joinPath(here, asking.entry.name), api.joinPath(here, name.trim()));
      return api.deleteFile(session, api.joinPath(here, asking.entry.name));
    };
    const failed = await run(work);
    if (failed) setError(failed);
    else onDone();
  };

  if (asking.type === "delete") {
    const { entry } = asking;
    const what = entry.kind === "folder" ? `the folder ${entry.name} and everything in it` : entry.name;
    return (
      <Dialog label={`Delete ${entry.name}?`} className="danger" onClose={onClose}>
        <div className="dialog-body">
          <h2 className="dialog-title">Delete {entry.name}?</h2>
          <p>This deletes {what} from {production ? "this production server" : "the server"}. It cannot be undone.</p>
          {error && <p className="bad" role="alert">{error}</p>}
          <div className="actions">
            <button type="button" className="risky" onClick={() => void submit()}>Delete</button>
            <button type="button" className="main" data-focus onClick={onClose}>Cancel</button>
          </div>
        </div>
      </Dialog>
    );
  }
  const title = asking.type === "folder" ? "New folder" : `Rename ${asking.entry.name}`;
  const valid = name.trim() !== "" && !name.includes("/") && name !== "." && name !== "..";
  return (
    <Dialog label={title} onClose={onClose}>
      <form className="dialog-body" onSubmit={(e) => { e.preventDefault(); if (valid) void submit(); }}>
        <h2 className="dialog-title">{title}</h2>
        <label className="field">Name
          <input data-focus required value={name} spellCheck={false} onChange={(e) => { setName(e.target.value); setError(""); }} />
        </label>
        {name.includes("/") && <p className="bad">A name cannot contain “/”.</p>}
        {error && <p className="bad" role="alert">{error}</p>}
        <div className="actions">
          <button type="button" className="bare" onClick={onClose}>Cancel</button>
          <button type="submit" className="main" disabled={!valid}>{asking.type === "folder" ? "Make folder" : "Rename"}</button>
        </div>
      </form>
    </Dialog>
  );
}
