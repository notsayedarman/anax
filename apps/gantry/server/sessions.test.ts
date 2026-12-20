import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { SessionStore } from "./sessions.ts";

function store(): SessionStore {
  return new SessionStore(mkdtempSync(join(tmpdir(), "gantry-sessions-")));
}

describe("SessionStore", () => {
  it("creates, appends and reads back parts in order", () => {
    const s = store();
    const meta = s.create("first");
    s.append(meta.id, { type: "text", text: "hello" });
    s.append(meta.id, { type: "reasoning", text: "why" });
    const record = s.get(meta.id);
    expect(record.meta.title).toBe("first");
    expect(record.parts).toEqual([
      { type: "text", text: "hello" },
      { type: "reasoning", text: "why" },
    ]);
    expect(s.list().map((m) => m.id)).toEqual([meta.id]);
  });

  it("forks a prefix into a new session that keeps its own writes", () => {
    const s = store();
    const meta = s.create("source");
    for (const text of ["a", "b", "c"]) s.append(meta.id, { type: "text", text });
    const fork = s.fork(meta.id, 2);
    expect(fork.forkedFrom).toBe(meta.id);
    expect(s.get(fork.id).parts.map((p) => ("text" in p ? p.text : ""))).toEqual(["a", "b"]);
    s.append(fork.id, { type: "text", text: "d" });
    expect(s.get(meta.id).parts).toHaveLength(3);
    expect(s.get(fork.id).parts).toHaveLength(3);
  });

  it("rejects ids that could escape the session directory", () => {
    const s = store();
    expect(() => s.get("../secret")).toThrow(/invalid session id/);
    expect(() => s.append("../../x", { type: "text", text: "x" })).toThrow(/invalid session id/);
  });

  it("rewrites the title without losing parts", () => {
    const s = store();
    const meta = s.create("old");
    s.append(meta.id, { type: "text", text: "kept" });
    const updated = s.title(meta.id, "new");
    expect(updated.title).toBe("new");
    expect(s.get(meta.id).parts).toHaveLength(1);
    expect(s.get(meta.id).parts).toEqual([{ type: "text", text: "kept" }]);
  });
});
