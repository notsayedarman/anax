import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ActionLog } from "./actions.ts";

describe("ActionLog", () => {
  it("appends entries with unique ids and lists newest first", () => {
    const log = new ActionLog(join(mkdtempSync(join(tmpdir(), "gantry-actions-")), "actions.jsonl"));
    const a = log.append({ tool: "runtime_ask", args: { inputs: [1] }, ok: true, output: "2" });
    const b = log.append({ tool: "runtime_draw", args: {}, ok: false, output: "denied", sessionId: "ses_x" });
    expect(a.id).not.toBe(b.id);
    const listed = log.list();
    expect(listed.map((e) => e.id)).toEqual([b.id, a.id]);
    expect(listed[0].sessionId).toBe("ses_x");
    expect(listed[1].output).toBe("2");
  });

  it("survives a restart by reading the existing file", () => {
    const path = join(mkdtempSync(join(tmpdir(), "gantry-actions-")), "actions.jsonl");
    const first = new ActionLog(path);
    const firstId = first.append({ tool: "runtime_state", args: {}, ok: true, output: "{}" }).id;
    const second = new ActionLog(path);
    expect(second.list()).toHaveLength(1);
    expect(second.append({ tool: "runtime_health", args: {}, ok: true, output: "{}" }).id).not.toBe(firstId);
  });

  it("returns an empty list before anything was written", () => {
    const log = new ActionLog(join(mkdtempSync(join(tmpdir(), "gantry-actions-")), "none.jsonl"));
    expect(log.list()).toEqual([]);
  });
});
