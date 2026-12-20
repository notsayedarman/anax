import { useEffect, useMemo, useState } from "react";

export type PaletteAction = {
  id: string;
  label: string;
  group: string;
  run: () => void;
};

export function CommandPalette(props: { open: boolean; onClose: () => void; actions: PaletteAction[] }) {
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const filtered = useMemo(
    () =>
      props.actions.filter((action) =>
        `${action.group} ${action.label}`.toLowerCase().includes(query.toLowerCase()),
      ),
    [props.actions, query],
  );

  useEffect(() => {
    if (props.open) {
      setQuery("");
      setIndex(0);
    }
  }, [props.open]);

  if (!props.open) return null;

  const run = (action: PaletteAction | undefined) => {
    if (!action) return;
    props.onClose();
    action.run();
  };

  return (
    <div className="overlay" role="dialog" aria-modal="true" aria-label="Command palette" onClick={props.onClose}>
      <div className="palette" onClick={(event) => event.stopPropagation()}>
        <input
          autoFocus
          placeholder="Run a command..."
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setIndex(0);
          }}
          onKeyDown={(event) => {
            if (event.key === "Escape") props.onClose();
            if (event.key === "ArrowDown") {
              event.preventDefault();
              setIndex((i) => Math.min(i + 1, filtered.length - 1));
            }
            if (event.key === "ArrowUp") {
              event.preventDefault();
              setIndex((i) => Math.max(i - 1, 0));
            }
            if (event.key === "Enter") run(filtered[index]);
          }}
        />
        <ul>
          {filtered.map((action, i) => (
            <li key={action.id}>
              <button className={i === index ? "palette__item palette__item--active" : "palette__item"} onClick={() => run(action)}>
                <span>{action.label}</span>
                <small>{action.group}</small>
              </button>
            </li>
          ))}
          {filtered.length === 0 ? <li className="muted">No matching command.</li> : null}
        </ul>
      </div>
    </div>
  );
}
