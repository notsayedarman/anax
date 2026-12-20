import type { AgentPart } from "../shared/protocol.ts";
import type { ActionLog } from "./actions.ts";
import type { PermissionBroker } from "./permissions.ts";
import type { RuntimeClient } from "./runtime.ts";
import type { SessionStore } from "./sessions.ts";
import { executeTool, openAiTools } from "./tools.ts";

export type AgentConfig = { baseUrl: string; apiKey: string; model: string; maxSteps: number };

export type AgentDeps = {
  sessions: SessionStore;
  actions: ActionLog;
  broker: PermissionBroker;
  runtime: RuntimeClient;
  workspace: string;
  config: AgentConfig;
  emit: (type: string, data: unknown) => void;
  fetchFn?: typeof fetch;
};

type ToolCall = { id: string; type: "function"; function: { name: string; arguments: string } };
type ChatMessage =
  | { role: "system" | "user"; content: string }
  | { role: "assistant"; content: string | null; tool_calls?: ToolCall[] }
  | { role: "tool"; tool_call_id: string; content: string };

const SYSTEM = `You are Gantry, the agent of a local Compact Mosaic runtime.
Use the runtime_* tools to inspect and change the Mind Image; never guess its state.
Mutating calls ask the user for permission. Explain briefly what you did and cite ledger numbers.
File tools are limited to the workspace. Prefer reading over writing.`;

function partToLine(part: AgentPart): string {
  switch (part.type) {
    case "user":
      return `User: ${part.text}`;
    case "text":
      return `Assistant: ${part.text}`;
    case "reasoning":
      return `Reasoning: ${part.text}`;
    case "tool_call":
      return `Tool ${part.tool}(${JSON.stringify(part.args)})`;
    case "tool_result":
      return `Tool ${part.tool} result: ${part.output}`;
    case "permission_denied":
      return `Tool ${part.tool} was denied`;
    case "error":
      return `Error: ${part.message}`;
  }
}

/**
 * One agent turn: append the user message, then loop over the provider until it
 * stops asking for tools. Every part is persisted and emitted as it happens.
 */
export class Agent {
  private deps: AgentDeps;

  constructor(deps: AgentDeps) {
    this.deps = deps;
  }

  async run(sessionId: string, text: string): Promise<void> {
    const { sessions, emit, broker, config } = this.deps;
    const history = sessions
      .get(sessionId)
      .parts.map(partToLine)
      .join("\n");
    sessions.append(sessionId, { type: "user", text });
    emit("agent.part", { sessionId, part: { type: "user", text } });

    const messages: ChatMessage[] = [{ role: "system", content: SYSTEM }];
    if (history) messages.push({ role: "user", content: `Transcript so far:\n${history}` });
    messages.push({ role: "user", content: text });

    for (let step = 0; step < config.maxSteps; step++) {
      let reply: { content: string; toolCalls: ToolCall[] };
      try {
        reply = await this.chat(messages);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        this.part(sessionId, { type: "error", message });
        return;
      }
      if (reply.content) this.part(sessionId, { type: "text", text: reply.content });
      if (reply.toolCalls.length === 0) {
        emit("agent.done", { sessionId });
        return;
      }
      messages.push({ role: "assistant", content: reply.content || null, tool_calls: reply.toolCalls });
      for (const call of reply.toolCalls) {
        const name = call.function.name;
        let args: Record<string, unknown> = {};
        try {
          args = call.function.arguments ? (JSON.parse(call.function.arguments) as Record<string, unknown>) : {};
        } catch {
          args = {};
        }
        this.part(sessionId, { type: "tool_call", id: call.id, tool: name, args, class: broker.classify(name) });
        const permission = await broker.request(sessionId, name, args);
        let outcome: { ok: boolean; output: string };
        if (permission.decision !== "allow") {
          outcome = { ok: false, output: `permission denied (${permission.reason})` };
          this.part(sessionId, { type: "permission_denied", id: call.id, tool: name });
        } else {
          outcome = await executeTool(name, args, {
            runtime: this.deps.runtime,
            workspace: this.deps.workspace,
            actions: this.deps.actions,
            sessionId,
          });
        }
        this.part(sessionId, { type: "tool_result", id: call.id, tool: name, ok: outcome.ok, output: outcome.output });
        messages.push({ role: "tool", tool_call_id: call.id, content: outcome.output });
      }
    }
    this.part(sessionId, { type: "error", message: `stopped after ${config.maxSteps} steps` });
  }

  private part(sessionId: string, part: AgentPart): void {
    this.deps.sessions.append(sessionId, part);
    this.deps.emit("agent.part", { sessionId, part });
  }

  private async chat(messages: ChatMessage[]): Promise<{ content: string; toolCalls: ToolCall[] }> {
    const { config } = this.deps;
    const doFetch = this.deps.fetchFn ?? fetch;
    const response = await doFetch(`${config.baseUrl.replace(/\/$/, "")}/chat/completions`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        ...(config.apiKey ? { authorization: `Bearer ${config.apiKey}` } : {}),
      },
      body: JSON.stringify({ model: config.model, messages, tools: openAiTools(), stream: true, temperature: 0 }),
      signal: AbortSignal.timeout(120_000),
    });
    if (!response.ok || !response.body) {
      throw new Error(`provider returned ${response.status}: ${(await response.text()).slice(0, 200)}`);
    }
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    let content = "";
    const calls = new Map<number, { id: string; name: string; args: string }>();
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      let newline = buffer.indexOf("\n");
      while (newline !== -1) {
        const line = buffer.slice(0, newline).trim();
        buffer = buffer.slice(newline + 1);
        newline = buffer.indexOf("\n");
        if (!line.startsWith("data:")) continue;
        const data = line.slice(5).trim();
        if (data === "[DONE]") continue;
        let chunk: {
          choices?: {
            delta?: {
              content?: string;
              tool_calls?: { index?: number; id?: string; function?: { name?: string; arguments?: string } }[];
            };
          }[];
        };
        try {
          chunk = JSON.parse(data) as typeof chunk;
        } catch {
          continue;
        }
        const delta = chunk.choices?.[0]?.delta;
        if (!delta) continue;
        if (delta.content) content += delta.content;
        for (const call of delta.tool_calls ?? []) {
          const index = call.index ?? 0;
          const current = calls.get(index) ?? { id: "", name: "", args: "" };
          if (call.id) current.id = call.id;
          if (call.function?.name) current.name += call.function.name;
          if (call.function?.arguments) current.args += call.function.arguments;
          calls.set(index, current);
        }
      }
    }
    const toolCalls: ToolCall[] = [...calls.values()]
      .filter((call) => call.name)
      .map((call, i) => ({
        id: call.id || `call_${i}`,
        type: "function" as const,
        function: { name: call.name, arguments: call.args },
      }));
    return { content, toolCalls };
  }
}
