import { createReadStream, existsSync, statSync } from "node:fs";
import { createServer } from "node:http";
import type { IncomingMessage, Server, ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { extname, join, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { config, ensureRuntimeDirs } from "./config.ts";
import { EventBus } from "./event-bus.ts";
import { SessionStore } from "./sessions.ts";
import { ActionLog } from "./actions.ts";
import { PermissionBroker } from "./permissions.ts";
import { RuntimeClient } from "./runtime.ts";
import { Agent } from "./agent.ts";
import type { AgentConfig } from "./agent.ts";

const MIME: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
  ".map": "application/json",
};

export type ServerOptions = {
  port?: number;
  host?: string;
  dataDir?: string;
  sessionDir?: string;
  actionsPath?: string;
  runtimeUrl?: string;
  workspace?: string;
  agent?: Partial<AgentConfig>;
  runtimeEvents?: boolean;
  fetchFn?: typeof fetch;
};

export type RunningServer = {
  server: Server;
  port: number;
  bus: EventBus;
  sessions: SessionStore;
  broker: PermissionBroker;
  close: () => Promise<void>;
};

function json(response: ServerResponse, status: number, body: unknown): void {
  response.writeHead(status, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
  response.end(JSON.stringify(body));
}

function errorBody(code: string, message: string): unknown {
  return { ok: false, error: { code, message } };
}

async function readBody(request: IncomingMessage, maxBytes: number): Promise<string> {
  const chunks: Buffer[] = [];
  let size = 0;
  for await (const chunk of request) {
    const buffer = chunk as Buffer;
    size += buffer.length;
    if (size > maxBytes) throw new HttpBodyError(413, "body too large");
    chunks.push(buffer);
  }
  return Buffer.concat(chunks).toString("utf8");
}

class HttpBodyError extends Error {
  status: number;

  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

/** Read and parse a JSON body, mapping client mistakes to 4xx. */
async function readJson(request: IncomingMessage): Promise<Record<string, unknown>> {
  const text = await readBody(request, config.maxBodyBytes);
  if (!text.trim()) return {};
  try {
    return JSON.parse(text) as Record<string, unknown>;
  } catch {
    throw new HttpBodyError(400, "invalid JSON body");
  }
}

function hostAllowed(host: string, port: number): boolean {
  return host === `127.0.0.1:${port}` || host === `localhost:${port}`;
}

function streamEvents(request: IncomingMessage, response: ServerResponse, bus: EventBus): void {
  response.writeHead(200, {
    "content-type": "text/event-stream",
    "cache-control": "no-cache",
    connection: "keep-alive",
  });
  const last = Number(request.headers["last-event-id"] ?? 0);
  const write = (event: { seq: number; type: string; data: unknown }) => {
    response.write(`id: ${event.seq}\nevent: ${event.type}\ndata: ${JSON.stringify(event.data)}\n\n`);
  };
  for (const event of bus.replayAfter(Number.isFinite(last) ? last : 0)) write(event);
  const off = bus.subscribe(write);
  const ping = setInterval(() => response.write(": ping\n\n"), 15_000);
  request.on("close", () => {
    clearInterval(ping);
    off();
  });
}

function serveStatic(request: IncomingMessage, response: ServerResponse, distDir: string): void {
  if (request.method !== "GET" && request.method !== "HEAD") {
    response.writeHead(405, { allow: "GET, HEAD" }).end();
    return;
  }
  const url = new URL(request.url ?? "/", "http://127.0.0.1");
  let pathname: string;
  try {
    pathname = decodeURIComponent(url.pathname);
  } catch {
    response.writeHead(400).end("Bad request");
    return;
  }
  if (pathname === "/") pathname = "/index.html";
  const resolved = resolve(distDir, `.${pathname}`);
  if (resolved !== distDir && !resolved.startsWith(distDir + sep)) {
    response.writeHead(403).end("Forbidden");
    return;
  }
  let file = resolved;
  if (!existsSync(file) || statSync(file).isDirectory()) file = join(distDir, "index.html");
  if (!existsSync(file)) {
    response.writeHead(404, { "content-type": "text/plain; charset=utf-8" });
    response.end("Frontend not built. Run `npm run build` first.");
    return;
  }
  const stats = statSync(file);
  response.writeHead(200, {
    "content-type": MIME[extname(file)] ?? "application/octet-stream",
    "content-length": stats.size,
    "cache-control": file.endsWith("index.html") ? "no-cache" : "public, max-age=31536000, immutable",
    "content-security-policy":
      "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; font-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
    "x-content-type-options": "nosniff",
    "referrer-policy": "no-referrer",
    "x-frame-options": "DENY",
  });
  if (request.method === "HEAD") {
    response.end();
    return;
  }
  createReadStream(file).pipe(response);
}

/** Build and start one Gantry server. Tests pass port 0 and temp directories. */
export async function startServer(options: ServerOptions = {}): Promise<RunningServer> {
  const dataDir = options.dataDir ?? config.dataDir;
  const sessionDir = options.sessionDir ?? join(dataDir, "sessions");
  const actionsPath = options.actionsPath ?? join(dataDir, "actions.jsonl");
  const runtimeUrl = options.runtimeUrl ?? config.runtimeUrl;
  const workspace = options.workspace ?? config.workspace;
  const agentConfig: AgentConfig = { ...config.agent, ...options.agent };

  const bus = new EventBus(config.eventLogLimit);
  const sessions = new SessionStore(sessionDir);
  const actions = new ActionLog(actionsPath);
  const broker = new PermissionBroker((request) => bus.publish("permission.request", request));
  const runtime = new RuntimeClient(runtimeUrl, options.fetchFn);
  const agent = new Agent({
    sessions,
    actions,
    broker,
    runtime,
    workspace,
    config: agentConfig,
    emit: (type, data) => bus.publish(type, data),
    fetchFn: options.fetchFn,
  });

  const controller = new AbortController();
  const pump = async () => {
    while (!controller.signal.aborted) {
      try {
        for await (const event of runtime.events(controller.signal)) bus.publish("runtime.event", event);
      } catch {
        if (controller.signal.aborted) return;
        await new Promise((resolveSleep) => setTimeout(resolveSleep, 2000));
      }
    }
  };
  if (options.runtimeEvents !== false) void pump();

  let boundPort = options.port ?? config.port;
  const server = createServer((request, response) => {
    void handle(request, response).catch((error: unknown) => {
      const status = error instanceof HttpBodyError ? error.status : 500;
      const code = status === 413 ? "too_large" : status === 400 ? "bad_request" : "internal";
      if (!response.headersSent) json(response, status, errorBody(code, String(error)));
      else response.end();
    });
  });

  const handle = async (request: IncomingMessage, response: ServerResponse): Promise<void> => {
    const url = new URL(request.url ?? "/", "http://127.0.0.1");
    const host = request.headers.host ?? "";
    if (!hostAllowed(host, boundPort)) {
      json(response, 403, errorBody("forbidden", "Host header does not name this server"));
      return;
    }
    const origin = request.headers.origin;
    if (origin && !config.allowedOrigins.has(origin)) {
      json(response, 403, errorBody("forbidden", "origin not allowed"));
      return;
    }

    if (request.method === "GET" && url.pathname === "/api/health") {
      json(response, 200, { ok: true, workspace, runtime: runtimeUrl, model: agentConfig.model, sessions: sessions.list().length });
      return;
    }
    if (request.method === "GET" && url.pathname === "/api/events") {
      streamEvents(request, response, bus);
      return;
    }
    if (request.method === "GET" && url.pathname === "/api/actions") {
      json(response, 200, { ok: true, actions: actions.list() });
      return;
    }
    if (url.pathname === "/api/sessions") {
      if (request.method === "GET") {
        json(response, 200, { ok: true, sessions: sessions.list() });
        return;
      }
      if (request.method === "POST") {
        const body = (await readJson(request)) as { title?: string };
        json(response, 201, { ok: true, session: sessions.create(typeof body.title === "string" ? body.title : undefined) });
        return;
      }
    }
    const sessionMatch = url.pathname.match(/^\/api\/sessions\/([^/]+)(?:\/(fork|message))?$/);
    if (sessionMatch) {
      const id = sessionMatch[1];
      const action = sessionMatch[2];
      try {
        if (request.method === "GET" && !action) {
          json(response, 200, { ok: true, ...sessions.get(id) });
          return;
        }
        if (request.method === "POST" && action === "fork") {
          const body = (await readJson(request)) as { at?: number };
          json(response, 201, { ok: true, session: sessions.fork(id, typeof body.at === "number" ? body.at : undefined) });
          return;
        }
        if (request.method === "POST" && action === "message") {
          const body = (await readJson(request)) as { text?: string };
          if (typeof body.text !== "string" || !body.text.trim()) {
            json(response, 400, errorBody("bad_request", "text is required"));
            return;
          }
          json(response, 202, { ok: true, accepted: true });
          void agent.run(id, body.text).catch((error: unknown) =>
            bus.publish("agent.error", { sessionId: id, message: String(error) }),
          );
          return;
        }
      } catch (error) {
        json(response, 404, errorBody("not_found", error instanceof Error ? error.message : String(error)));
        return;
      }
    }
    const permissionMatch = url.pathname.match(/^\/api\/permissions\/([^/]+)$/);
    if (permissionMatch && request.method === "POST") {
      const body = (await readJson(request)) as { decision?: string; allowSession?: boolean };
      if (body.decision !== "allow" && body.decision !== "deny") {
        json(response, 400, errorBody("bad_request", "decision must be allow or deny"));
        return;
      }
      if (!broker.decide(permissionMatch[1], body.decision, body.allowSession === true)) {
        json(response, 404, errorBody("not_found", "unknown permission request"));
        return;
      }
      json(response, 200, { ok: true });
      return;
    }
    if (url.pathname === "/api" || url.pathname.startsWith("/api/")) {
      json(response, 404, errorBody("not_found", `unknown endpoint ${url.pathname}`));
      return;
    }
    if (url.pathname.startsWith("/runtime/")) {
      const body = request.method === "GET" || request.method === "HEAD" ? undefined : await readBody(request, config.maxBodyBytes);
      const target = `${runtimeUrl.replace(/\/$/, "")}${url.pathname.slice("/runtime".length)}${url.search}`;
      try {
        const upstream = await fetch(target, {
          method: request.method,
          headers: {
            "content-type": request.headers["content-type"] ?? "application/json",
            accept: request.headers.accept ?? "application/json",
          },
          body,
        });
        response.writeHead(upstream.status, {
          "content-type": upstream.headers.get("content-type") ?? "application/json",
          "cache-control": "no-store",
        });
        if (upstream.body) {
          for await (const chunk of upstream.body as unknown as AsyncIterable<Uint8Array>) response.write(chunk);
        }
        response.end();
      } catch (error) {
        json(response, 502, errorBody("runtime_unavailable", String(error)));
      }
      return;
    }
    serveStatic(request, response, config.distDir);
  };

  await new Promise<void>((resolveListen) => server.listen(options.port ?? config.port, options.host ?? config.host, resolveListen));
  boundPort = (server.address() as AddressInfo).port;

  return {
    server,
    port: boundPort,
    bus,
    sessions,
    broker,
    close: async () => {
      controller.abort();
      await new Promise<void>((resolveClose) => server.close(() => resolveClose()));
    },
  };
}

const isMain =
  process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  ensureRuntimeDirs();
  void startServer().then(({ port }) => {
    console.log(`gantry harness on http://${config.host}:${port}`);
    console.log(`workspace: ${config.workspace}`);
    console.log(`runtime: ${config.runtimeUrl}`);
  });
}
