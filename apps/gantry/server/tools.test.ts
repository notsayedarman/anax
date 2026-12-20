import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it, vi } from "vitest";
import { ActionLog } from "./actions.ts";
import type { RuntimeClient } from "./runtime.ts";
import { executeTool, openAiTools, toolDefs } from "./tools.ts";

function setup() {
  const dir = mkdtempSync(join(tmpdir(), "gantry-tools-"));
  const runtime = {
    get: vi.fn(async () => ({ ok: true, state: 1 })),
    post: vi.fn(async () => ({ ok: true, ledgerSeq: 7 })),
  };
  const actions = new ActionLog(join(dir, "actions.jsonl"));
  return {
    dir,
    runtime,
    actions,
    context: { runtime: runtime as unknown as RuntimeClient, workspace: dir, actions, sessionId: "ses_1" },
  };
}

describe("tools", () => {
  it("has unique names and a schema for every tool", () => {
    const defs = toolDefs();
    const names = defs.map((d) => d.name);
    expect(new Set(names).size).toBe(names.length);
    for (const tool of openAiTools()) {
      expect(tool.type).toBe("function");
      expect(tool.function.parameters.type).toBe("object");
    }
    expect(names).toContain("runtime_assimilate");
    expect(names).toContain("run_shell");
  });

  it("routes a runtime read through GET and logs the action", async () => {
    const { context, runtime, actions } = setup();
    const outcome = await executeTool("runtime_state", {}, context);
    expect(outcome.ok).toBe(true);
    expect(runtime.get).toHaveBeenCalledWith("/api/state");
    const logged = actions.list();
    expect(logged).toHaveLength(1);
    expect(logged[0]).toMatchObject({ tool: "runtime_state", ok: true, sessionId: "ses_1" });
  });

  it("routes a runtime write through POST with only the declared fields", async () => {
    const { context, runtime, actions } = setup();
    const outcome = await executeTool("runtime_ask", { inputs: [3, 9], junk: "ignored" }, context);
    expect(outcome.ok).toBe(true);
    expect(runtime.post).toHaveBeenCalledWith("/api/ask", { inputs: [3, 9] });
    expect(actions.list()[0].ledgerSeq).toBe(7);
  });

  it("keeps file tools inside the workspace", async () => {
    const { context } = setup();
    expect((await executeTool("write_file", { path: "notes/a.txt", content: "hi" }, context)).ok).toBe(false);
    expect((await executeTool("write_file", { path: "a.txt", content: "hi" }, context)).ok).toBe(true);
    expect(await executeTool("read_file", { path: "a.txt" }, context)).toEqual({ ok: true, output: "hi" });
    const escape = await executeTool("read_file", { path: "../secret" }, context);
    expect(escape.ok).toBe(false);
    expect(escape.output).toMatch(/\.\./);
  });

  it("runs a shell command in the workspace", async () => {
    const { context } = setup();
    const outcome = await executeTool("run_shell", { command: "pwd" }, context);
    expect(outcome.ok).toBe(true);
    expect(JSON.parse(outcome.output).stdout.trim()).toBe(context.workspace);
  });

  it("returns an error for an unknown tool", async () => {
    const { context } = setup();
    expect(await executeTool("rm_everything", {}, context)).toEqual({ ok: false, output: "unknown tool rm_everything" });
  });
});
