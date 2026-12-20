import { useCallback, useEffect, useState } from "react";
import type { ActionEntry, SessionMeta } from "../../shared/protocol.ts";
import type { GantryState } from "../lib/gantry-state.ts";

export function SessionRail(props: {
  sessions: SessionMeta[];
  active: string | null;
  onSelect: (id: string) => void;
  onNew: () => void;
  onFork: () => void;
}) {
  return (
    <section className="rail" aria-label="Sessions">
      <div className="rail__head">
        <h2>Sessions</h2>
        <div className="rail__buttons">
          <button onClick={props.onNew} title="New session">+</button>
          <button onClick={props.onFork} title="Fork session" disabled={!props.active}>⑂</button>
        </div>
      </div>
      <nav className="rail__list">
        {props.sessions.length === 0 ? <p className="muted">No sessions yet.</p> : null}
        {props.sessions.map((session) => (
          <button
            key={session.id}
            className={session.id === props.active ? "rail__item rail__item--active" : "rail__item"}
            onClick={() => props.onSelect(session.id)}
            title={session.id}
          >
            <span>{session.title}</span>
            <small>{session.createdAt.slice(0, 16).replace("T", " ")}</small>
          </button>
        ))}
      </nav>
    </section>
  );
}

type RuntimeCall = (path: string, body?: unknown) => Promise<unknown>;

const TABS = ["image", "methods", "ledger", "budget", "actions", "events"] as const;
type Tab = (typeof TABS)[number];

const ENDPOINT: Record<Exclude<Tab, "actions" | "events">, string> = {
  image: "image",
  methods: "methods",
  ledger: "ledger",
  budget: "resource",
};

export function Inspector(props: {
  runtime: RuntimeCall;
  listActions: () => Promise<unknown>;
  state: GantryState;
}) {
  const [tab, setTab] = useState<Tab>("image");
  const [data, setData] = useState<unknown>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(
    async (which: Tab) => {
      setError(null);
      try {
        if (which === "events") return setData(props.state.events);
        if (which === "actions") return setData(await props.listActions());
        setData(await props.runtime(ENDPOINT[which]));
      } catch (e) {
        setData(null);
        setError(e instanceof Error ? e.message : String(e));
      }
    },
    [props],
  );

  useEffect(() => {
    void load(tab);
  }, [tab, load]);

  const actionItems =
    (data as { actions?: ActionEntry[] } | null)?.actions ?? [];

  return (
    <section className="inspector" aria-label="Runtime inspector">
      <div className="inspector__tabs" role="tablist">
        {TABS.map((t) => (
          <button key={t} role="tab" aria-selected={t === tab} className={t === tab ? "tab tab--active" : "tab"} onClick={() => setTab(t)}>
            {t}
          </button>
        ))}
      </div>
      <div className="inspector__body">
        {error ? <p className="error">{error}</p> : null}
        {tab === "actions" ? (
          actionItems.length === 0 ? (
            <p className="muted">No actions yet.</p>
          ) : (
            <ul className="actions">
              {actionItems.map((action) => (
                <li key={action.id}>
                  <strong>{action.tool}</strong> {action.ok ? "ok" : "failed"}
                  <pre>{action.output.slice(0, 300)}</pre>
                </li>
              ))}
            </ul>
          )
        ) : tab === "events" ? (
          <ul className="events">
            {(data as GantryState["events"]).map((event) => (
              <li key={event.seq}>
                <span>{event.seq}</span> {event.type}
              </li>
            ))}
          </ul>
        ) : (
          <pre className="json">{JSON.stringify(data, null, 2)}</pre>
        )}
      </div>
    </section>
  );
}

export function StatusBar(props: { state: GantryState }) {
  return (
    <footer className="statusbar">
      <span>conn: {props.state.connection}</span>
      <span>session: {props.state.activeSession ?? "none"}</span>
      <span>seq: {props.state.lastSeq}</span>
      <span>{props.state.busy ? "agent: working" : "agent: idle"}</span>
      <span className="statusbar__runtime">runtime: {props.state.runtime?.event ?? "waiting"}</span>
    </footer>
  );
}
