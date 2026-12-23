import { useState } from "react";
import { type Snippet, asProblem, deleteSnippet, saveSnippet } from "./api";
import { Dialog } from "./dialogs";
import { IconButton } from "./icons";

const blank: Snippet = { id: "", name: "", command: "" };

/** Lists saved commands and edits one at a time. Pasting happens from the palette. */
export function Snippets({ snippets, onChanged, onClose }: {
  snippets: Snippet[];
  onChanged: () => Promise<void>;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState<Snippet>(blank);
  const [error, setError] = useState("");
  const set = (change: Partial<Snippet>) => setDraft((d) => ({ ...d, ...change }));
  const run = async (work: Promise<unknown>) => {
    try {
      await work;
      setDraft(blank);
      setError("");
      await onChanged();
    } catch (e) {
      setError(asProblem(e).title);
    }
  };

  return (
    <Dialog label="Snippets" className="wide" onClose={onClose}>
      <form className="dialog-body" onSubmit={(e) => { e.preventDefault(); void run(saveSnippet(draft)); }}>
        <h2 className="dialog-title">Snippets</h2>
        <p className="quiet">Paste one from the palette (Ctrl+Shift+K) in a session. Ornith never presses Enter for you.</p>
        {snippets.length > 0 && (
          <ul className="snippet-list" aria-label="Saved snippets">
            {snippets.map((s) => (
              <li key={s.id} className={s.id === draft.id ? "current" : ""}>
                <button type="button" className="snippet-row" aria-label={`Edit ${s.name}`} onClick={() => setDraft(s)}>
                  <b>{s.name}</b>
                  <code>{s.command}</code>
                </button>
                <IconButton icon="close" label={`Delete ${s.name}`} onClick={() => void run(deleteSnippet(s.id))} />
              </li>
            ))}
          </ul>
        )}
        <div className="fields">
          <label className="field grow">Name
            <input data-focus required value={draft.name} placeholder="Disk usage" onChange={(e) => set({ name: e.target.value })} />
          </label>
        </div>
        <label className="field">Command
          <textarea required rows={3} spellCheck={false} value={draft.command} placeholder="df -h /" onChange={(e) => set({ command: e.target.value })} />
        </label>
        {error && <p className="bad" role="alert">{error}</p>}
        <div className="actions">
          {draft.id && <button type="button" className="bare" onClick={() => setDraft(blank)}>New snippet</button>}
          <button type="button" className="bare" onClick={onClose}>Close</button>
          <button type="submit" className="main">{draft.id ? "Save changes" : "Add snippet"}</button>
        </div>
      </form>
    </Dialog>
  );
}
