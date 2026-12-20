import { useEffect, useState } from "react";
import { CommandPalette } from "./components/CommandPalette.tsx";
import type { PaletteAction } from "./components/CommandPalette.tsx";
import { Composer, PermissionDialog, Transcript } from "./components/Chat.tsx";
import { Inspector, SessionRail, StatusBar } from "./components/Sidebar.tsx";
import { useGantry } from "./lib/use-gantry.ts";

export default function App() {
  const gantry = useGantry();
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { state } = gantry;

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPaletteOpen((open) => !open);
      }
      if (event.key === "Escape") setPaletteOpen(false);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const guard =
    (fn: () => Promise<unknown>) =>
    () => {
      fn().catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
    };

  const actions: PaletteAction[] = [
    { id: "new", label: "New session", group: "Session", run: guard(() => gantry.newSession()) },
    { id: "fork", label: "Fork current session", group: "Session", run: guard(() => gantry.forkSession()) },
    { id: "refresh", label: "Refresh sessions", group: "Session", run: guard(() => gantry.refreshSessions()) },
    {
      id: "focus",
      label: "Focus composer",
      group: "Interface",
      run: () => document.getElementById("composer-input")?.focus(),
    },
  ];

  const permission = state.permissions[0];

  return (
    <div className="app">
      <header className="header">
        <div>
          <h1>Gantry</h1>
          <p className="muted">Compact Mosaic runtime harness</p>
        </div>
        <div className="header__right">
          <span className={`dot dot--${state.connection}`} aria-hidden="true" />
          <span>{state.connection}</span>
          <button onClick={() => setPaletteOpen(true)} title="Command palette (Ctrl+K)">⌘K</button>
        </div>
      </header>

      {error ? (
        <p className="error" role="alert" onClick={() => setError(null)} title="click to dismiss">
          {error}
        </p>
      ) : null}

      <div className="grid">
        <SessionRail
          sessions={state.sessions}
          active={state.activeSession}
          onSelect={(id) => guard(() => gantry.selectSession(id))()}
          onNew={guard(() => gantry.newSession())}
          onFork={guard(() => gantry.forkSession())}
        />
        <main className="conversation" aria-label="Conversation">
          <Transcript parts={state.parts} />
          <Composer
            onSend={(text) => guard(() => gantry.sendMessage(text))()}
            busy={state.busy}
            disabled={!state.activeSession}
          />
        </main>
        <Inspector runtime={gantry.runtime} listActions={gantry.listActions} state={state} />
      </div>

      <StatusBar state={state} />
      <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} actions={actions} />
      {permission ? (
        <PermissionDialog
          request={permission}
          onDecide={(id, decision, allowSession) =>
            guard(() => gantry.decidePermission(id, decision, allowSession))()
          }
        />
      ) : null}
    </div>
  );
}
