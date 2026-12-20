import { describe, expect, it, vi } from "vitest";
import { RuntimeClient, RuntimeError } from "./runtime.ts";

function fakeFetch(handler: (url: string, init?: RequestInit) => Response | Promise<Response>): typeof fetch {
  return ((input: string | URL | Request, init?: RequestInit) =>
    handler(String(input), init)) as typeof fetch;
}

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

describe("RuntimeClient", () => {
  it("gets and parses JSON", async () => {
    const client = new RuntimeClient("http://runtime:1", fakeFetch(() => json({ ok: true, value: 3 })));
    await expect(client.get("/api/state")).resolves.toEqual({ ok: true, value: 3 });
  });

  it("maps an error body to a RuntimeError", async () => {
    const client = new RuntimeClient(
      "http://runtime:1",
      fakeFetch(() => json({ ok: false, error: { code: "conflict", message: "no image" } }, 409)),
    );
    const error = await client.get("/api/image").catch((e: unknown) => e);
    expect(error).toBeInstanceOf(RuntimeError);
    expect((error as RuntimeError).status).toBe(409);
    expect((error as RuntimeError).code).toBe("conflict");
    expect((error as RuntimeError).message).toBe("no image");
  });

  it("posts a JSON body", async () => {
    const seen: { url?: string; body?: string; method?: string } = {};
    const client = new RuntimeClient(
      "http://runtime:1/",
      fakeFetch((url, init) => {
        seen.url = url;
        seen.method = init?.method;
        seen.body = String(init?.body);
        return json({ ok: true });
      }),
    );
    await client.post("/api/ask", { inputs: [3, 9] });
    expect(seen.url).toBe("http://runtime:1/api/ask");
    expect(seen.method).toBe("POST");
    expect(JSON.parse(seen.body!)).toEqual({ inputs: [3, 9] });
  });

  it("parses SSE frames from the event stream", async () => {
    const body = new ReadableStream<Uint8Array>({
      start(controller) {
        const encoder = new TextEncoder();
        controller.enqueue(encoder.encode('event: image.changed\ndata: {"version":2}\n\n'));
        controller.enqueue(encoder.encode("event: ping\ndata: text\n\n"));
        controller.close();
      },
    });
    const client = new RuntimeClient(
      "http://runtime:1",
      fakeFetch(() => new Response(body, { status: 200 })),
    );
    const events = [];
    for await (const event of client.events(new AbortController().signal)) events.push(event);
    expect(events).toEqual([
      { event: "image.changed", data: { version: 2 } },
      { event: "ping", data: "text" },
    ]);
  });

  it("fails when the event stream is unavailable", async () => {
    const client = new RuntimeClient("http://runtime:1", fakeFetch(() => new Response("no", { status: 503 })));
    const iterator = client.events(new AbortController().signal);
    await expect(iterator.next()).rejects.toBeInstanceOf(RuntimeError);
  });

  it("passes a timeout signal to fetch", async () => {
    const spy = vi.fn((_url: string, init?: RequestInit) => {
      expect(init?.signal).toBeInstanceOf(AbortSignal);
      return json({ ok: true });
    });
    const client = new RuntimeClient("http://runtime:1", fakeFetch(spy));
    await client.get("/api/health");
    expect(spy).toHaveBeenCalledOnce();
  });
});
