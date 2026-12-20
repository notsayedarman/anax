import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { mkdirSync } from "node:fs";

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const port = Number(process.env.GANTRY_PORT ?? 8645);

export const config = {
  appRoot,
  distDir: join(appRoot, "dist"),
  dataDir: process.env.GANTRY_DATA_DIR
    ? resolve(process.env.GANTRY_DATA_DIR)
    : join(appRoot, ".gantry"),
  sessionDir: process.env.GANTRY_SESSION_DIR
    ? resolve(process.env.GANTRY_SESSION_DIR)
    : join(appRoot, ".gantry", "sessions"),
  actionsPath: process.env.GANTRY_ACTIONS_PATH
    ? resolve(process.env.GANTRY_ACTIONS_PATH)
    : join(appRoot, ".gantry", "actions.jsonl"),
  workspace: process.env.GANTRY_CWD ? resolve(process.env.GANTRY_CWD) : resolve(appRoot, "..", ".."),
  host: "127.0.0.1",
  port,
  runtimeUrl: process.env.GANTRY_RUNTIME_URL ?? "http://127.0.0.1:8644",
  maxBodyBytes: 1024 * 1024,
  eventLogLimit: 2000,
  agent: {
    baseUrl: process.env.GANTRY_BASE_URL ?? "http://127.0.0.1:8081/v1",
    apiKey: process.env.GANTRY_API_KEY ?? "",
    model: process.env.GANTRY_MODEL ?? "granite-4.0-h-1b",
    maxSteps: Number(process.env.GANTRY_MAX_STEPS ?? 8),
  },
  allowedOrigins: new Set([
    `http://127.0.0.1:${port}`,
    `http://localhost:${port}`,
    "http://127.0.0.1:5175",
    "http://localhost:5175",
  ]),
};

export function ensureRuntimeDirs(): void {
  mkdirSync(config.sessionDir, { recursive: true });
  mkdirSync(dirname(config.actionsPath), { recursive: true });
}
