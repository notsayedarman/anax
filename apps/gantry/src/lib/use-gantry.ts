import { useCallback, useEffect, useReducer } from "react";
import type { AgentPart, PermissionDecision, SessionMeta } from "../../shared/protocol.ts";
import { initialState, reduce } from "./gantry-state.ts";

const EVENT_TYPES = [
  "agent.part",
  "agent.done",
  "agent.error",
  "permission.request",
  "runtime.event",
  "image.changed",
  "image.opened",
  "image.created",
  "image.saved",
  "branch.changed",
  "budget.refused",
  "budget.admitted",
  "budget.released",
  "spatial.saved",
  "env.opened",
  "env.observation",
  "env.closed",
];

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, {
    ...init,
    headers: { "content-type": "application/json", ...(init?.headers ?? {}) },
  });
  const body = (await response.json()) as { ok?: boolean; error?: { message?: string } } & T;
  if (!response.ok || body.ok === false) {
    throw new Error(body.error?.message ?? `request failed: ${response.status}`);
  }
  return body;
}

/** Server event stream plus the commands the UI can issue. */
export function useGantry() {
  const [state, dispatch] = useReducer(reduce, initialState);

  useEffect(() => {
    if (typeof EventSource === "undefined") {
      dispatch({ type: "connection", connection: "closed" });
      return;
    }
    const source = new EventSource("/api/events");
    source.onopen = () => dispatch({ type: "connection", connection: "open" });
    source.onerror = () => dispatch({ type: "connection", connection: "closed" });
    const handler = (message: MessageEvent) => {
      let data: unknown;
      try {
        data = JSON.parse(message.data);
      } catch {
        return;
      }
      dispatch({
        type: "event",
        event: { seq: Number(message.lastEventId || 0), type: message.type, data },
      });
    };
    for (const type of EVENT_TYPES) source.addEventListener(type, handler as EventListener);
    return () => source.close();
  }, []);

  const refreshSessions = useCallback(async () => {
    const body = await api<{ sessions: SessionMeta[] }>("/api/sessions");
    dispatch({ type: "sessions", sessions: body.sessions });
  }, []);

  useEffect(() => {
    void refreshSessions();
  }, [refreshSessions]);

  const newSession = useCallback(
    async (title?: string) => {
      const body = await api<{ session: SessionMeta }>("/api/sessions", {
        method: "POST",
        body: JSON.stringify({ title }),
      });
      dispatch({ type: "session-loaded", meta: body.session, parts: [] });
      await refreshSessions();
      return body.session;
    },
    [refreshSessions],
  );

  const selectSession = useCallback(async (id: string) => {
    const body = await api<{ meta: SessionMeta; parts: AgentPart[] }>(`/api/sessions/${id}`);
    dispatch({ type: "session-loaded", meta: body.meta, parts: body.parts });
  }, []);

  const sendMessage = useCallback(
    async (text: string) => {
      if (!state.activeSession || !text.trim()) return;
      dispatch({ type: "sent" });
      await api(`/api/sessions/${state.activeSession}/message`, {
        method: "POST",
        body: JSON.stringify({ text }),
      });
    },
    [state.activeSession],
  );

  const forkSession = useCallback(async () => {
    if (!state.activeSession) return;
    const body = await api<{ session: SessionMeta }>(`/api/sessions/${state.activeSession}/fork`, {
      method: "POST",
      body: "{}",
    });
    dispatch({ type: "session-loaded", meta: body.session, parts: [] });
    await refreshSessions();
  }, [state.activeSession, refreshSessions]);

  const decidePermission = useCallback(
    async (id: string, decision: PermissionDecision, allowSession = false) => {
      await api(`/api/permissions/${id}`, {
        method: "POST",
        body: JSON.stringify({ decision, allowSession }),
      });
      dispatch({ type: "permission-resolved", id });
    },
    [],
  );

  const runtime = useCallback(async (path: string, body?: unknown) => {
    return body === undefined
      ? api(`/runtime/api/${path}`)
      : api(`/runtime/api/${path}`, { method: "POST", body: JSON.stringify(body) });
  }, []);

  const listActions = useCallback(async () => api("/api/actions"), []);

  return {
    state,
    refreshSessions,
    newSession,
    selectSession,
    sendMessage,
    forkSession,
    decidePermission,
    runtime,
    listActions,
  };
}
