// @vitest-environment node
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { startServer } from "./index.ts";
import type { RunningServer } from "./index.ts";

let running: RunningServer | undefined;

async function start(): Promise<string> {
  running = await startServer({
    port: 0,
    dataDir: mkdtempSync(join(tmpdir(), "gantry-index-")),
    runtimeEvents: false,
  });
  return `http://127.0.0.1:${running.port}`;
}

afterEach(async () => {
  await running?.close();
  running = undefined;
});

describe("gantry server", () => {
  it("reports health on loopback", async () => {
    const base = await start();
    const body = (await (await fetch(`${base}/api/health`)).json()) as { ok: boolean; model: string };
    expect(body.ok).toBe(true);
    expect(body.model).toBeTruthy();
  });

  it("creates, lists, reads and forks sessions over HTTP", async () => {
    const base = await start();
    const created = (await (
      await fetch(`${base}/api/sessions`, { method: "POST", body: JSON.stringify({ title: "demo" }) })
    ).json()) as { session: { id: string; title: string } };
    expect(created.session.title).toBe("demo");
    const list = (await (await fetch(`${base}/api/sessions`)).json()) as { sessions: { id: string }[] };
    expect(list.sessions.map((s) => s.id)).toContain(created.session.id);
    const read = (await (await fetch(`${base}/api/sessions/${created.session.id}`)).json()) as {
      meta: { id: string };
      parts: unknown[];
    };
    expect(read.meta.id).toBe(created.session.id);
    const fork = (await (
      await fetch(`${base}/api/sessions/${created.session.id}/fork`, { method: "POST", body: "{}" })
    ).json()) as { session: { forkedFrom: string } };
    expect(fork.session.forkedFrom).toBe(created.session.id);
  });

  it("rejects an oversized or malformed body with a 4xx", async () => {
    const base = await start();
    const tooLarge = await fetch(`${base}/api/sessions`, {
      method: "POST",
      body: "x".repeat(1024 * 1024 + 10),
    });
    expect(tooLarge.status).toBe(413);
    const malformed = await fetch(`${base}/api/sessions`, { method: "POST", body: "{not json" });
    expect(malformed.status).toBe(400);
  });

  it("rejects unknown permission requests and unknown endpoints", async () => {
    const base = await start();
    const permission = await fetch(`${base}/api/permissions/nope`, {
      method: "POST",
      body: JSON.stringify({ decision: "allow" }),
    });
    expect(permission.status).toBe(404);
    const unknown = await fetch(`${base}/api/nope`);
    expect(unknown.status).toBe(404);
  });

  it("replays events over SSE and honors Last-Event-ID", async () => {
    const base = await start();
    running!.bus.publish("test.one", { n: 1 });
    running!.bus.publish("test.two", { n: 2 });
    const controller = new AbortController();
    const response = await fetch(`${base}/api/events`, { headers: { "last-event-id": "1" }, signal: controller.signal });
    expect(response.headers.get("content-type")).toContain("text/event-stream");
    const reader = response.body!.getReader();
    const { value } = await reader.read();
    const text = new TextDecoder().decode(value);
    expect(text).toContain("event: test.two");
    expect(text).not.toContain("event: test.one");
    controller.abort();
    await reader.cancel().catch(() => {});
  });
});
