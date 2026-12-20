import { render, screen } from "@testing-library/react";
import * as axe from "axe-core";
import { describe, expect, it, vi } from "vitest";
import App from "./App.tsx";
import { initialState } from "./lib/gantry-state.ts";

vi.mock("./lib/use-gantry.ts", () => ({
  useGantry: () => ({
    state: {
      ...initialState,
      connection: "open",
      sessions: [{ id: "ses_1", title: "Demo", createdAt: "2026-12-20T10:00:00Z" }],
      activeSession: "ses_1",
      parts: [
        { type: "user", text: "hi" },
        { type: "text", text: "hello" },
        { type: "tool_call", id: "c1", tool: "runtime_state", args: {}, class: "read" },
        { type: "tool_result", id: "c1", tool: "runtime_state", ok: true, output: "{}" },
      ],
      runtime: { event: "image.changed", data: { version: 2 } },
    },
    newSession: vi.fn(),
    selectSession: vi.fn(),
    sendMessage: vi.fn(),
    forkSession: vi.fn(),
    decidePermission: vi.fn(),
    runtime: vi.fn(async () => ({})),
    listActions: vi.fn(async () => ({ actions: [] })),
    refreshSessions: vi.fn(),
  }),
}));

describe("App", () => {
  it("renders the session rail, transcript and inspector", () => {
    render(<App />);
    expect(screen.getByRole("heading", { name: "Gantry" })).toBeInTheDocument();
    expect(screen.getByText("hello")).toBeInTheDocument();
    expect(screen.getByRole("log")).toBeInTheDocument();
    expect(screen.getByRole("tablist")).toBeInTheDocument();
    expect(screen.getByText("Demo")).toBeInTheDocument();
    expect(screen.getByText("conn: open")).toBeInTheDocument();
  });

  it("has no axe violations", async () => {
    const { container } = render(<App />);
    const results = await axe.run(container);
    expect(results.violations).toEqual([]);
  });
});
