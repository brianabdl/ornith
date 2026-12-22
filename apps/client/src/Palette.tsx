import { useState } from "react";
import type { Host } from "./api";
import { Dialog } from "./dialogs";
import { Icon, type IconName, Keys } from "./icons";
import { via } from "./route";

interface Item {
  icon: IconName;
  name: string;
  note: string;
  run: () => void;
}

/** Names come before addresses and routes, so Enter never opens a host that only passes through a match. */
function rank({ name, note }: Item, wanted: string) {
  const at = name.toLowerCase().indexOf(wanted);
  if (at === 0) return 0;
  if (at > 0) return 1;
  return note.toLowerCase().includes(wanted) ? 2 : 3;
}

export function Palette({ hosts, onConnect, onAdd, onClose }: {
  hosts: Host[];
  onConnect: (host: Host) => void;
  onAdd: () => void;
  onClose: () => void;
}) {
  const [text, setText] = useState("");
  const [picked, setPicked] = useState(0);
  const wanted = text.trim().toLowerCase();
  const items: Item[] = [
    ...hosts.map((h) => ({ icon: "server" as const, name: h.name, note: `${h.address}, ${via(h, hosts)}`, run: () => onConnect(h) })),
    { icon: "plus" as const, name: "Add host", note: "", run: onAdd },
  ]
    .map((item) => ({ ...item, rank: rank(item, wanted) }))
    .filter((i) => i.rank < 3)
    .sort((a, b) => a.rank - b.rank);
  const current = Math.min(picked, items.length - 1);

  return (
    <Dialog label="Find or connect" className="palette" onClose={onClose}>
      <label className="palette-search">
        <Icon name="search" size={18} />
        <input
          data-focus
          value={text}
          placeholder="Find or connect"
          aria-label="Find or connect"
          role="combobox"
          aria-expanded="true"
          aria-controls="palette-list"
          aria-activedescendant={items.length ? `item-${current}` : undefined}
          onChange={(e) => {
            setText(e.target.value);
            setPicked(0);
          }}
          onKeyDown={(e) => {
            const move = { ArrowDown: 1, ArrowUp: -1 }[e.key];
            if (move && items.length) {
              e.preventDefault();
              setPicked((current + move + items.length) % items.length);
            } else if (e.key === "Enter") {
              items[current]?.run();
            }
          }}
        />
      </label>
      <div id="palette-list" role="listbox" aria-label="Results" className="palette-list">
        {items.map((item, i) => (
          <div
            key={`${item.name}-${i}`}
            id={`item-${i}`}
            role="option"
            aria-selected={i === current}
            ref={(el) => {
              if (i === current) el?.scrollIntoView({ block: "nearest" });
            }}
            onMouseMove={() => setPicked(i)}
            onClick={item.run}
          >
            <Icon name={item.icon} />
            <b>{item.name}</b>
            <span className="quiet">{item.note}</span>
          </div>
        ))}
        {items.length === 0 && <p className="quiet empty">No host matches “{text}”.</p>}
      </div>
      <footer><span><Keys>↑</Keys> <Keys>↓</Keys> Move</span><span><Keys>Enter</Keys> Open</span></footer>
    </Dialog>
  );
}
