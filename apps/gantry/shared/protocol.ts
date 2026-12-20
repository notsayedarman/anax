/** Wire types shared by the Gantry server and the browser client. */

export type ToolClass = "read" | "reversible" | "irreversible";

export type AgentPart =
  | { type: "user"; text: string }
  | { type: "text"; text: string }
  | { type: "reasoning"; text: string }
  | { type: "tool_call"; id: string; tool: string; args: Record<string, unknown>; class: ToolClass }
  | { type: "tool_result"; id: string; tool: string; ok: boolean; output: string }
  | { type: "permission_denied"; id: string; tool: string }
  | { type: "error"; message: string };

export type SessionMeta = {
  id: string;
  title: string;
  createdAt: string;
  forkedFrom?: string;
};

export type SessionRecord = {
  meta: SessionMeta;
  parts: AgentPart[];
};

export type PermissionRequest = {
  id: string;
  sessionId: string;
  tool: string;
  args: Record<string, unknown>;
  class: ToolClass;
};

export type PermissionDecision = "allow" | "deny";

export type BusEvent = {
  seq: number;
  type: string;
  data: unknown;
};

export type ActionEntry = {
  id: string;
  ts: string;
  sessionId?: string;
  tool: string;
  args: Record<string, unknown>;
  ok: boolean;
  output: string;
  ledgerSeq?: number;
};

export type RuntimeToolResult = {
  ok: boolean;
  [key: string]: unknown;
};
