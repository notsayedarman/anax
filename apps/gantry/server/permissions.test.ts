import { describe, expect, it } from "vitest";
import { PermissionBroker, classifyTool } from "./permissions.ts";
import type { PermissionRequest } from "../shared/protocol.ts";

describe("classifyTool", () => {
  it("maps the tool surface to the three classes", () => {
    expect(classifyTool("runtime_state")).toBe("read");
    expect(classifyTool("runtime_assimilate")).toBe("reversible");
    expect(classifyTool("run_shell")).toBe("irreversible");
    expect(classifyTool("write_file")).toBe("irreversible");
    expect(classifyTool("unknown_tool")).toBe("irreversible");
  });
});

describe("PermissionBroker", () => {
  it("lets reads through without asking", async () => {
    const seen: PermissionRequest[] = [];
    const broker = new PermissionBroker((r) => seen.push(r));
    const outcome = await broker.request("ses_1", "runtime_state", {});
    expect(outcome.decision).toBe("allow");
    expect(seen).toEqual([]);
  });

  it("waits for a decision on a reversible call", async () => {
    let request: PermissionRequest | undefined;
    const broker = new PermissionBroker((r) => (request = r));
    const pending = broker.request("ses_1", "runtime_assimilate", { dataset: "x.csv" });
    expect(request?.tool).toBe("runtime_assimilate");
    expect(request?.class).toBe("reversible");
    expect(broker.decide(request!.id, "allow")).toBe(true);
    await expect(pending).resolves.toEqual({ decision: "allow", reason: "user" });
    expect(broker.pendingRequests()).toEqual([]);
  });

  it("denies on refusal and on timeout", async () => {
    let request: PermissionRequest | undefined;
    const broker = new PermissionBroker((r) => (request = r), 10);
    const refused = broker.request("ses_1", "run_shell", { command: "rm -rf /" });
    broker.decide(request!.id, "deny");
    await expect(refused).resolves.toEqual({ decision: "deny", reason: "user" });
    await expect(broker.request("ses_1", "run_shell", { command: "ls" })).resolves.toEqual({
      decision: "deny",
      reason: "timeout",
    });
  });

  it("remembers a class allowed for the session", async () => {
    let request: PermissionRequest | undefined;
    const broker = new PermissionBroker((r) => (request = r));
    const first = broker.request("ses_1", "runtime_draw", {});
    broker.decide(request!.id, "allow", true);
    await first;
    await expect(broker.request("ses_1", "runtime_ablate", {})).resolves.toEqual({
      decision: "allow",
      reason: "session-allow",
    });
    // Irreversible stays prompted even after a reversible session allow.
    const shell = broker.request("ses_1", "run_shell", {});
    expect(broker.pendingRequests()).toHaveLength(1);
    broker.decide(broker.pendingRequests()[0].id, "deny");
    await shell;
  });

  it("ignores an unknown request id", () => {
    const broker = new PermissionBroker(() => {});
    expect(broker.decide("nope", "allow")).toBe(false);
  });
});
