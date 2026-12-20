import type { AgentPart, BusEvent, PermissionRequest, SessionMeta } from "../../shared/protocol.ts";

export type Connection = "connecting" | "open" | "closed";

export type GantryState = {
  connection: Connection;
  lastSeq: number;
  sessions: SessionMeta[];
  activeSession: string | null;
  parts: AgentPart[];
  permissions: PermissionRequest[];
  busy: boolean;
  events: BusEvent[];
  runtime: { event: string; data: unknown } | null;
};

export const initialState: GantryState = {
  connection: "connecting",
  lastSeq: 0,
  sessions: [],
  activeSession: null,
  parts: [],
  permissions: [],
  busy: false,
  events: [],
  runtime: null,
};

export type GantryAction =
  | { type: "connection"; connection: Connection }
  | { type: "sessions"; sessions: SessionMeta[] }
  | { type: "session-loaded"; meta: SessionMeta; parts: AgentPart[] }
  | { type: "sent" }
  | { type: "event"; event: BusEvent }
  | { type: "permission-resolved"; id: string };

const MAX_EVENTS = 500;

/** Pure reducer over server events. Sequence numbers make replay idempotent. */
export function reduce(state: GantryState, action: GantryAction): GantryState {
  switch (action.type) {
    case "connection":
      return { ...state, connection: action.connection };
    case "sessions":
      return { ...state, sessions: action.sessions };
    case "session-loaded":
      return { ...state, activeSession: action.meta.id, parts: action.parts, busy: false };
    case "sent":
      return { ...state, busy: true };
    case "permission-resolved":
      return { ...state, permissions: state.permissions.filter((p) => p.id !== action.id) };
    case "event": {
      const event = action.event;
      if (event.seq <= state.lastSeq) return state;
      const next: GantryState = {
        ...state,
        lastSeq: event.seq,
        events: [...state.events, event].slice(-MAX_EVENTS),
      };
      switch (event.type) {
        case "agent.part": {
          const data = event.data as { sessionId: string; part: AgentPart };
          if (data.sessionId !== state.activeSession) return next;
          return { ...next, parts: [...next.parts, data.part] };
        }
        case "agent.done": {
          const data = event.data as { sessionId: string };
          return data.sessionId === state.activeSession ? { ...next, busy: false } : next;
        }
        case "agent.error": {
          const data = event.data as { sessionId: string; message: string };
          return data.sessionId === state.activeSession
            ? { ...next, busy: false, parts: [...next.parts, { type: "error", message: data.message }] }
            : next;
        }
        case "permission.request":
          return { ...next, permissions: [...next.permissions, event.data as PermissionRequest] };
        case "runtime.event":
          return { ...next, runtime: event.data as { event: string; data: unknown } };
        default:
          return next;
      }
    }
  }
}
