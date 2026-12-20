/**
 * End-to-end check with no mocks: the real Rust runtime API, the real Gantry
 * server, a real Mind Image.
 *
 *   1. start `mosaic-cli serve` on a free loopback port
 *   2. start Gantry against it
 *   3. create an image, assimilate a CSV, ask a question
 *   4. delete the source CSV and ask the same question again
 *   5. verify identity/routing after reload
 *
 * Usage (from apps/gantry): node scripts/e2e.ts
 * Requires target/debug/mosaic-cli (cargo build -p mosaic-cli).
 */
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { startServer } from "../server/index.ts";

const repoRoot = join(import.meta.dirname, "..", "..", "..");
const runtimeBin = join(repoRoot, "target", "debug", "mosaic-cli");

function assert(condition: unknown, message: string): asserts condition {
  if (!condition) throw new Error(message);
}

function freePort(): Promise<number> {
  return new Promise((resolvePort, reject) => {
    const probe = createServer();
    probe.on("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const address = probe.address();
      const port = typeof address === "object" && address ? address.port : 0;
      probe.close(() => resolvePort(port));
    });
  });
}

async function waitForOk(url: string, timeoutMs = 30_000): Promise<void> {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const response = await fetch(url);
      if (response.ok) return;
    } catch {
      // not up yet
    }
    await new Promise((resolveSleep) => setTimeout(resolveSleep, 100));
  }
  throw new Error(`timed out waiting for ${url}`);
}

async function main(): Promise<void> {
  assert(existsSync(runtimeBin), `missing ${runtimeBin}: run cargo build -p mosaic-cli first`);
  const workspace = mkdtempSync(join(tmpdir(), "gantry-e2e-"));
  const runtimePort = await freePort();
  const gantryPort = await freePort();
  let runtimeLog = "";
  const runtime = spawn(runtimeBin, ["serve", "--port", String(runtimePort), "--workspace", workspace], {
    cwd: repoRoot,
    stdio: ["ignore", "pipe", "pipe"],
  });
  runtime.stdout.on("data", (chunk: Buffer) => (runtimeLog += chunk.toString()));
  runtime.stderr.on("data", (chunk: Buffer) => (runtimeLog += chunk.toString()));

  const gantry = await startServer({
    port: gantryPort,
    dataDir: join(workspace, ".gantry"),
    runtimeUrl: `http://127.0.0.1:${runtimePort}`,
    workspace,
    agent: { baseUrl: "http://127.0.0.1:1/v1", apiKey: "", model: "unused", maxSteps: 2 },
  });

  const call = async (path: string, body?: unknown): Promise<Record<string, unknown>> => {
    const response = await fetch(`http://127.0.0.1:${gantryPort}/runtime/api/${path}`, {
      method: body === undefined ? "GET" : "POST",
      headers: { "content-type": "application/json" },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
    const parsed = (await response.json()) as Record<string, unknown> & { ok?: boolean };
    if (!response.ok || parsed.ok === false) throw new Error(`${path} failed: ${JSON.stringify(parsed)}`);
    return parsed;
  };

  try {
    await waitForOk(`http://127.0.0.1:${runtimePort}/api/health`);
    const health = (await (await fetch(`http://127.0.0.1:${gantryPort}/api/health`)).json()) as { ok: boolean };
    assert(health.ok === true, "gantry health failed");

    const rows: string[] = [];
    for (let i = 0; i < 30; i++) {
      const y = (i * 7) % 5;
      rows.push(`${i},${y},${i + y}`);
    }
    const csv = join(workspace, "arith.csv");
    writeFileSync(csv, `${rows.join("\n")}\n`);

    const created = await call("image/create", { path: "mind.mosaic" });
    assert((created.identity as { version?: number })?.version === 1, "image must start at v1");

    const learned = await call("assimilate", { dataset: "arith.csv" });
    assert(learned.committed === 1, `expected one committed method, got ${JSON.stringify(learned)}`);

    const first = await call("ask", { inputs: [3, 9] });
    assert(first.value === 12, `expected 12, got ${JSON.stringify(first)}`);

    renameSync(csv, `${csv}.gone`);
    const second = await call("ask", { inputs: [3, 9] });
    assert(second.value === 12, `answer must survive source removal, got ${JSON.stringify(second)}`);

    const verified = await call("image/verify", {});
    assert(verified.pass === true, `reload verification failed: ${JSON.stringify(verified)}`);

    const methods = await call("methods");
    assert(methods.count === 1, "one verified method expected");

    const waitForRuntimeEvent = async (): Promise<boolean> => {
      for (let i = 0; i < 20; i++) {
        if (gantry.bus.lastSeq() > 0) return true;
        await call("image/save", {});
        await new Promise((resolveSleep) => setTimeout(resolveSleep, 150));
      }
      return false;
    };
    assert(await waitForRuntimeEvent(), "runtime events must have reached the Gantry bus");
    console.log(
      `E2E PASS: assimilate -> ask ${String(first.value)} -> source removed -> ask ${String(second.value)}; verify=${String(verified.pass)}; methods=${String(methods.count)}; bus events=${gantry.bus.lastSeq()}`,
    );
  } finally {
    await gantry.close();
    runtime.kill("SIGTERM");
    if (runtime.exitCode === null && runtime.signalCode === null) {
      await new Promise<void>((resolveExit) => runtime.once("exit", () => resolveExit()));
    }
    rmSync(workspace, { recursive: true, force: true });
    if (runtimeLog.trim()) console.error(runtimeLog.trim());
  }
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(1);
});
