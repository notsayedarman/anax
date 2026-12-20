// @vitest-environment node
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it, vi } from "vitest";
import { ActionLog } from "./actions.ts";
import { Agent } from "./agent.ts";
import { PermissionBroker } from "./permissions.ts";
import type { RuntimeClient } from "./runtime.ts";
import { SessionStore } from "./sessions.ts";

const TOOL_CALL =
  'data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"runtime_state","arguments":"{}"}}]}}]}\n\ndata: [DONE]\n\n';
const SHELL_CALL =
  'data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_s","function":{"name":"run_shell","arguments":"{\\"command\\":\\"touch touched\\"}"}}]}}]}\n\ndata: [DONE]\n\n';
const TEXT = 'data: {"choices":[{"delta":{"content":"done"}}]}\n\ndata: [DONE]\n\n';

async function provider(responses: string[]): Promise<{ url: string; close: () => Promise<void> }> {
  let n = 0;
  const server = createServer((request, response) => {
    request.resume();
    request.on("end", () => {
      response.writeHead(200, { "content-type": "text/event-stream" });
      response.end(responses[Math.min(n++, responses.length - 1)]);
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  return {
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/v1`,
    close: () => new Promise<void>((resolve) => server.close(() => resolve())),
  };
}

function setup(url: string, broker: PermissionBroker) {
  const dir = mkdtempSync(join(tmpdir(), "gantry-agent-"));
  const runtime = {
    get: vi.fn(async () => ({ ok: true })),
    post: vi.fn(async () => ({ ok: true, ledgerSeq: 1 })),
  } as unknown as RuntimeClient;
  const sessions = new SessionStore(join(dir, "sessions"));
  const actions = new ActionLog(join(dir, "actions.jsonl"));
  const events: { type: string; data: unknown }[] = [];
  const agent = new Agent({
    sessions,
    actions,
    broker,
    runtime,
    workspace: dir,
    config: { baseUrl: url, apiKey: "", model: "test", maxSteps: 3 },
    emit: (type, data) => events.push({ type, data }),
  });
  const session = sessions.create("test");
  return { dir, agent, sessions, actions, events, session };
}

describe("Agent", () => {
  it("executes a read tool and finishes with text", async () => {
    const p = await provider([TOOL_CALL, TEXT]);
    const broker = new PermissionBroker(() => {});
    const { agent, sessions, actions, events, session } = setup(p.url, broker);
    await agent.run(session.id, "what is the state?");
    await p.close();
    const parts = sessions.get(session.id).parts;
    expect(parts.map((part) => part.type)).toEqual(["user", "tool_call", "tool_result", "text"]);
    expect(parts[2]).toMatchObject({ type: "tool_result", ok: true });
    expect(actions.list()).toHaveLength(1);
    expect(events.map((e) => e.type)).toContain("agent.done");
  });

  it("never runs an irreversible tool the user denies", async () => {
    const p = await provider([SHELL_CALL, TEXT]);
    const broker = new PermissionBroker(() => {}, 10);
    const { agent, sessions, actions, session, dir } = setup(p.url, broker);
    await agent.run(session.id, "touch it");
    await p.close();
    const parts = sessions.get(session.id).parts;
    expect(parts.some((part) => part.type === "permission_denied")).toBe(true);
    const result = parts.find((part) => part.type === "tool_result");
    expect(result).toMatchObject({ ok: false, output: "permission denied (timeout)" });
    expect(actions.list()).toHaveLength(0);
    expect(require("node:fs").existsSync(join(dir, "touched"))).toBe(false);
  });

  it("records a provider failure as an error part", async () => {
    const broker = new PermissionBroker(() => {});
    const { agent, sessions, session } = setup("http://127.0.0.1:1/v1", broker);
    await agent.run(session.id, "hello");
    const last = sessions.get(session.id).parts.at(-1);
    expect(last?.type).toBe("error");
  });
});
