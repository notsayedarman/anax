/** Typed client for the Compact Mosaic runtime API and its SSE feed. */

export class RuntimeError extends Error {
  status: number;
  code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.status = status;
    this.code = code;
    this.name = "RuntimeError";
  }
}

export type RuntimeEvent = { event: string; data: unknown };

export class RuntimeClient {
  private baseUrl: string;
  private fetchFn: typeof fetch;

  constructor(baseUrl: string, fetchFn: typeof fetch = fetch) {
    this.baseUrl = baseUrl;
    this.fetchFn = fetchFn;
  }

  private url(path: string): string {
    return `${this.baseUrl.replace(/\/$/, "")}${path}`;
  }

  private async parse(response: Response): Promise<unknown> {
    const text = await response.text();
    let body: unknown = null;
    try {
      body = text ? JSON.parse(text) : null;
    } catch {
      throw new RuntimeError(response.status, "bad_response", text.slice(0, 200));
    }
    if (!response.ok) {
      const error = (body as { error?: { code?: string; message?: string } } | null)?.error;
      throw new RuntimeError(
        response.status,
        error?.code ?? "runtime_error",
        error?.message ?? `runtime returned ${response.status}`,
      );
    }
    return body;
  }

  async get(path: string): Promise<unknown> {
    const response = await this.fetchFn(this.url(path), {
      headers: { accept: "application/json" },
      signal: AbortSignal.timeout(30_000),
    });
    return this.parse(response);
  }

  async post(path: string, body: unknown = {}): Promise<unknown> {
    const response = await this.fetchFn(this.url(path), {
      method: "POST",
      headers: { "content-type": "application/json", accept: "application/json" },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(120_000),
    });
    return this.parse(response);
  }

  /** Consume the runtime event stream until the signal aborts. */
  async *events(signal: AbortSignal): AsyncGenerator<RuntimeEvent> {
    const response = await this.fetchFn(this.url("/api/events"), { signal });
    if (!response.ok || !response.body) {
      throw new RuntimeError(response.status, "events_unavailable", "runtime event stream unavailable");
    }
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    try {
      while (true) {
        const { value, done } = await reader.read();
        if (done) return;
        buffer += decoder.decode(value, { stream: true });
        let split = buffer.indexOf("\n\n");
        while (split !== -1) {
          const frame = buffer.slice(0, split);
          buffer = buffer.slice(split + 2);
          let event = "message";
          const data: string[] = [];
          for (const line of frame.split("\n")) {
            if (line.startsWith("event:")) event = line.slice(6).trim();
            else if (line.startsWith("data:")) data.push(line.slice(5).trim());
          }
          if (data.length > 0) {
            const text = data.join("\n");
            let parsed: unknown = text;
            try {
              parsed = JSON.parse(text);
            } catch {
              // Plain-text data is passed through.
            }
            yield { event, data: parsed };
          }
          split = buffer.indexOf("\n\n");
        }
      }
    } finally {
      reader.cancel().catch(() => {});
    }
  }
}
