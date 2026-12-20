import { describe, expect, it } from "vitest";
import { initialState, reduce } from "./gantry-state.ts";
import type { BusEvent } from "../../shared/protocol.ts";

const event = (seq: number, type: string, data: unknown): BusEvent => ({ seq, type, data });

describe("gantry reducer", () => {
  it("ignores replayed events at or below the last sequence", () => {
    const once = reduce(initialState, { type: "event", event: event(5, "runtime.event", { event: "x", data: 1 }) });
    const twice = reduce(once, { type: "event", event: event(5, "runtime.event", { event: "x", data: 1 }) });
    expect(twice).toBe(once);
    expect(twice.events).toHaveLength(1);
    expect(twice.lastSeq).toBe(5);
  });

  it("appends agent parts only for the active session", () => {
    const state = { ...initialState, activeSession: "a" };
    const forA = reduce(state, {
      type: "event",
      event: event(1, "agent.part", { sessionId: "a", part: { type: "text", text: "hi" } }),
    });
    expect(forA.parts).toEqual([{ type: "text", text: "hi" }]);
    const forB = reduce(forA, {
      type: "event",
      event: event(2, "agent.part", { sessionId: "b", part: { type: "text", text: "other" } }),
    });
    expect(forB.parts).toEqual([{ type: "text", text: "hi" }]);
  });

  it("tracks busy from sent to done", () => {
    const sent = reduce({ ...initialState, activeSession: "a" }, { type: "sent" });
    expect(sent.busy).toBe(true);
    const done = reduce(sent, { type: "event", event: event(1, "agent.done", { sessionId: "a" }) });
    expect(done.busy).toBe(false);
  });

  it("queues permission requests and removes them when resolved", () => {
    const request = { id: "p1", sessionId: "a", tool: "run_shell", args: { command: "ls" }, class: "irreversible" as const };
    const asked = reduce(initialState, { type: "event", event: event(1, "permission.request", request) });
    expect(asked.permissions).toEqual([request]);
    expect(reduce(asked, { type: "permission-resolved", id: "p1" }).permissions).toEqual([]);
  });

  it("loads a session and clears the transcript on switch", () => {
    const loaded = reduce(initialState, {
      type: "session-loaded",
      meta: { id: "a", title: "A", createdAt: "now" },
      parts: [{ type: "text", text: "old" }],
    });
    expect(loaded.activeSession).toBe("a");
    expect(loaded.parts).toHaveLength(1);
    const other = reduce(loaded, {
      type: "session-loaded",
      meta: { id: "b", title: "B", createdAt: "now" },
      parts: [],
    });
    expect(other.activeSession).toBe("b");
    expect(other.parts).toEqual([]);
  });

  it("records an agent error part and stops the busy state", () => {
    const state = { ...initialState, activeSession: "a", busy: true };
    const errored = reduce(state, { type: "event", event: event(1, "agent.error", { sessionId: "a", message: "boom" }) });
    expect(errored.busy).toBe(false);
    expect(errored.parts.at(-1)).toEqual({ type: "error", message: "boom" });
  });

  it("keeps the event log bounded", () => {
    let state = initialState;
    for (let i = 1; i <= 600; i++) state = reduce(state, { type: "event", event: event(i, "noise", i) });
    expect(state.events).toHaveLength(500);
    expect(state.events.at(-1)?.seq).toBe(600);
  });
});
