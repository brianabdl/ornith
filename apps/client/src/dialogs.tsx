import { type ReactNode, useEffect, useRef, useState } from "react";
import type { SecretNeed, TrustNeed } from "./api";
import { Icon } from "./icons";

export function Dialog({ label, className = "", onClose, children }: {
  label: string;
  className?: string;
  onClose: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    // Opening a dialog focuses its first button, which may be the risky one.
    // Whatever is marked with data-focus wins instead.
    ref.current?.showModal();
    ref.current?.querySelector<HTMLElement>("[data-focus]")?.focus();
  }, []);
  return (
    <dialog
      ref={ref}
      aria-label={label}
      className={className}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onMouseDown={(e) => e.target === ref.current && onClose()}
    >
      {children}
    </dialog>
  );
}

export function SecretDialog({ need, onDone, onClose }: {
  need: SecretNeed;
  onDone: (value: string) => void;
  onClose: () => void;
}) {
  const [value, setValue] = useState("");
  return (
    <Dialog label={need.label} onClose={onClose}>
      <form
        className="dialog-body"
        onSubmit={(e) => {
          e.preventDefault();
          if (value) onDone(value);
        }}
      >
        <label className="field">
          <span className="dialog-title">{need.label}</span>
          <input type="password" data-focus autoComplete="off" value={value} onChange={(e) => setValue(e.target.value)} />
        </label>
        <p className="quiet">Kept in memory until you quit Ornith. It is not saved to disk.</p>
        <div className="actions">
          <button type="button" className="bare" onClick={onClose}>Cancel</button>
          <button type="submit" className="main" disabled={!value}>Continue</button>
        </div>
      </form>
    </Dialog>
  );
}

function Fingerprint({ label, value, tone }: { label: string; value: string; tone: string }) {
  return (
    <div className="fingerprint">
      <span className={tone}>{label}</span>
      <code>{value}</code>
    </div>
  );
}

export function TrustDialog({ need, name, onTrust, onClose }: {
  need: TrustNeed;
  name: string;
  onTrust: () => void;
  onClose: () => void;
}) {
  if (need.trusted.length === 0) {
    return (
      <Dialog label={`Trust ${name}?`} onClose={onClose}>
        <div className="dialog-body">
          <h2 className="dialog-title">Is this really {name}?</h2>
          <p>You have not connected to {need.host} before. Compare this fingerprint with the one from whoever runs the server.</p>
          <Fingerprint label="Fingerprint" value={need.fingerprint} tone="quiet" />
          <div className="actions">
            <button type="button" className="bare" data-focus onClick={onClose}>Cancel</button>
            <button type="button" className="main" onClick={onTrust}>Trust and connect</button>
          </div>
        </div>
      </Dialog>
    );
  }
  return (
    <Dialog label={`This may not be ${name}`} className="danger" onClose={onClose}>
      <div className="dialog-body">
        <h2 className="dialog-title with-icon"><span className="bad"><Icon name="alert" size={20} /></span>This may not be {name}</h2>
        <p>The server showed a different host key than last time. That happens after a reinstall, or when someone is intercepting the connection. Ornith has not signed in.</p>
        {need.trusted.map((f) => <Fingerprint key={f} label="Trusted key" value={f} tone="good" />)}
        <Fingerprint label="Key shown now" value={need.fingerprint} tone="bad" />
        <p className="quiet">Compare the new key with whoever runs the server before you replace it.</p>
        <div className="actions">
          <button type="button" className="risky" onClick={onTrust}>Replace trusted key</button>
          <button type="button" className="main" data-focus onClick={onClose}>Stay disconnected</button>
        </div>
      </div>
    </Dialog>
  );
}

export function PasteDialog({ text, name, onPaste, onClose }: {
  text: string;
  name: string;
  onPaste: () => void;
  onClose: () => void;
}) {
  const lines = text.replace(/\r?\n$/, "").split(/\r?\n/);
  const shown = lines.slice(0, 8);
  return (
    <Dialog label={`Paste ${lines.length} lines into ${name}?`} className="danger" onClose={onClose}>
      <div className="dialog-body">
        <h2 className="dialog-title with-icon"><span className="bad"><Icon name="alert" size={20} /></span>Paste {lines.length} lines into {name}?</h2>
        <p>{name} is a production host. A line break runs the command before it, so each line below may run as soon as you paste.</p>
        <pre className="paste-preview">{shown.join("\n")}{lines.length > shown.length && `\n… and ${lines.length - shown.length} more`}</pre>
        <div className="actions">
          <button type="button" className="risky" onClick={onPaste}>Paste</button>
          <button type="button" className="main" data-focus onClick={onClose}>Cancel</button>
        </div>
      </div>
    </Dialog>
  );
}
