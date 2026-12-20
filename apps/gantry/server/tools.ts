import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { relative, join } from "node:path";
import type { ToolClass } from "../shared/protocol.ts";
import type { ActionLog } from "./actions.ts";
import type { RuntimeClient } from "./runtime.ts";
import { workspacePath } from "./workspace.ts";

export type ToolContext = {
  runtime: RuntimeClient;
  workspace: string;
  actions: ActionLog;
  sessionId?: string;
};

export type ToolDef = {
  name: string;
  description: string;
  class: ToolClass;
  parameters: Record<string, unknown>;
  run: (args: Record<string, unknown>, ctx: ToolContext) => Promise<unknown>;
};

export type ToolOutcome = { ok: boolean; output: string };

const str = (args: Record<string, unknown>, key: string): string | undefined =>
  typeof args[key] === "string" ? (args[key] as string) : undefined;
const num = (args: Record<string, unknown>, key: string): number | undefined =>
  typeof args[key] === "number" ? (args[key] as number) : undefined;

function runtimeTool(
  name: string,
  description: string,
  method: "GET" | "POST",
  path: string,
  properties: Record<string, unknown>,
  cls: ToolClass,
): ToolDef {
  return {
    name,
    description,
    class: cls,
    parameters: { type: "object", properties, additionalProperties: false },
    run: async (args, ctx) => {
      if (method === "GET") return ctx.runtime.get(path);
      const body: Record<string, unknown> = {};
      for (const key of Object.keys(properties)) if (args[key] !== undefined) body[key] = args[key];
      return ctx.runtime.post(path, body);
    },
  };
}

const p = {
  path: { type: "string", description: "Path relative to the workspace" },
  line: { type: "number", description: "Optional line to inspect" },
};

/** Every tool the harness exposes to the model and the UI. */
export function toolDefs(): ToolDef[] {
  return [
    runtimeTool("runtime_health", "Runtime health and version", "GET", "/api/health", {}, "read"),
    runtimeTool("runtime_state", "Runtime state: active image, identity, budget", "GET", "/api/state", {}, "read"),
    runtimeTool("runtime_image", "Full active Mind Image: identity, compartments, facets, ledger, claims", "GET", "/api/image", {}, "read"),
    runtimeTool("runtime_methods", "Verified methods in the active image", "GET", "/api/methods", {}, "read"),
    runtimeTool("runtime_ledger", "Ledger records of the active image", "GET", "/api/ledger", {}, "read"),
    runtimeTool("runtime_branch", "Memory branches and the active one", "GET", "/api/branch", {}, "read"),
    runtimeTool("runtime_resource", "VRAM residency and budget", "GET", "/api/resource", {}, "read"),
    runtimeTool("runtime_image_open", "Open an existing .mosaic image, replacing the active one", "POST", "/api/image/open", { path: p.path }, "irreversible"),
    runtimeTool("runtime_image_create", "Create a new .mosaic image", "POST", "/api/image/create", { path: p.path }, "reversible"),
    runtimeTool("runtime_image_save", "Save the active image durably", "POST", "/api/image/save", {}, "reversible"),
    runtimeTool("runtime_image_verify", "Reload the image and compare identity and routing", "POST", "/api/image/verify", {}, "reversible"),
    runtimeTool("runtime_assimilate", "Induce and verify numeric methods from a CSV dataset", "POST", "/api/assimilate", { dataset: p.path, maxNodes: { type: "number" }, minHeldOut: { type: "number" } }, "reversible"),
    runtimeTool("runtime_assimilate_text", "Induce and verify text-transform methods from a TSV dataset", "POST", "/api/assimilate-text", { dataset: p.path, maxOps: { type: "number" } }, "reversible"),
    runtimeTool("runtime_ask", "Answer a numeric query from verified methods", "POST", "/api/ask", { inputs: { type: "array", items: { type: "number" } } }, "reversible"),
    runtimeTool("runtime_apply_text", "Apply the verified text method to one input", "POST", "/api/apply-text", { input: { type: "string" } }, "reversible"),
    runtimeTool("runtime_ablate", "Compare flat, arity-filtered and indexed lookup", "POST", "/api/ablate", { mode: { type: "string", enum: ["image", "synthetic"] }, methods: { type: "number" }, queries: { type: "number" }, repeats: { type: "number" }, arities: { type: "number" } }, "reversible"),
    runtimeTool("runtime_draw", "Render verified methods as an SVG sheet", "POST", "/api/draw", { out: p.path }, "reversible"),
    runtimeTool("runtime_env_open", "Open a MiniGrid environment session", "POST", "/api/env/open", { envId: { type: "string" }, mapSize: { type: "number" }, seed: { type: "number" } }, "reversible"),
    runtimeTool("runtime_env_step", "Step the environment (action 0-6)", "POST", "/api/env/step", { action: { type: "number" } }, "reversible"),
    runtimeTool("runtime_env_close", "Close the environment session", "POST", "/api/env/close", {}, "reversible"),
    runtimeTool("runtime_map_image", "Save, load or resume the spatial map in a Mind Image", "POST", "/api/env/map-image", { op: { type: "string", enum: ["save", "load", "resume"] }, image: p.path, compartment: { type: "string" }, maxSteps: { type: "number" } }, "reversible"),
    runtimeTool("runtime_sense", "Run one pooled sense (text, vision, hearing, speech)", "POST", "/api/sense", { kind: { type: "string" }, input: { type: "string" }, output: { type: "string" } }, "reversible"),
    runtimeTool("runtime_branch_op", "Fork, snapshot, roll back, evict or switch a memory branch", "POST", "/api/branch", { op: { type: "string" }, id: { type: "string" }, parent: { type: "string" } }, "reversible"),
    runtimeTool("runtime_resource_admit", "Admit an object into VRAM against the budget", "POST", "/api/resource/admit", { name: { type: "string" }, mib: { type: "number" } }, "reversible"),
    runtimeTool("runtime_resource_release", "Release a resident object", "POST", "/api/resource/release", { name: { type: "string" } }, "reversible"),
    {
      name: "read_file",
      description: "Read a text file in the workspace",
      class: "read",
      parameters: { type: "object", properties: p, additionalProperties: false },
      run: async (args, ctx) => {
        const path = workspacePath(ctx.workspace, str(args, "path") ?? "");
        return readFileSync(path, "utf8").slice(0, 256 * 1024);
      },
    },
    {
      name: "list_files",
      description: "List files in the workspace (recursive, bounded)",
      class: "read",
      parameters: { type: "object", properties: { path: p.path }, additionalProperties: false },
      run: async (args, ctx) => {
        const root = workspacePath(ctx.workspace, str(args, "path") ?? ".");
        const out: string[] = [];
        const walk = (dir: string): void => {
          if (out.length >= 500) return;
          for (const entry of readdirSync(dir).sort()) {
            if (entry === "node_modules" || entry === ".git" || entry === "target") continue;
            const full = join(dir, entry);
            if (statSync(full).isDirectory()) walk(full);
            else out.push(relative(ctx.workspace, full));
            if (out.length >= 500) return;
          }
        };
        if (statSync(root).isDirectory()) walk(root);
        else out.push(relative(ctx.workspace, root));
        return out;
      },
    },
    {
      name: "search_files",
      description: "Search file contents with a regular expression",
      class: "read",
      parameters: { type: "object", properties: { pattern: { type: "string" }, path: p.path }, required: ["pattern"], additionalProperties: false },
      run: async (args, ctx) => {
        const pattern = new RegExp(str(args, "pattern") ?? "");
        const root = workspacePath(ctx.workspace, str(args, "path") ?? ".");
        const out: string[] = [];
        const walk = (dir: string): void => {
          if (out.length >= 100) return;
          for (const entry of readdirSync(dir).sort()) {
            if (entry === "node_modules" || entry === ".git" || entry === "target") continue;
            const full = join(dir, entry);
            if (statSync(full).isDirectory()) walk(full);
            else if (statSync(full).size < 512 * 1024) {
              const lines = readFileSync(full, "utf8").split("\n");
              for (const [i, line] of lines.entries()) {
                if (pattern.test(line)) out.push(`${relative(ctx.workspace, full)}:${i + 1}: ${line.slice(0, 200)}`);
                if (out.length >= 100) return;
              }
            }
          }
        };
        walk(root);
        return out;
      },
    },
    {
      name: "write_file",
      description: "Write a text file in the workspace (overwrites)",
      class: "irreversible",
      parameters: { type: "object", properties: { ...p, content: { type: "string" } }, required: ["path", "content"], additionalProperties: false },
      run: async (args, ctx) => {
        const path = workspacePath(ctx.workspace, str(args, "path") ?? "");
        writeFileSync(path, str(args, "content") ?? "");
        return { wrote: relative(ctx.workspace, path), bytes: Buffer.byteLength(str(args, "content") ?? "") };
      },
    },
    {
      name: "run_shell",
      description: "Run a shell command in the workspace (30 s limit)",
      class: "irreversible",
      parameters: { type: "object", properties: { command: { type: "string" }, timeoutMs: { type: "number" } }, required: ["command"], additionalProperties: false },
      run: async (args, ctx) => {
        const result = spawnSync("bash", ["-lc", str(args, "command") ?? ""], {
          cwd: ctx.workspace,
          timeout: num(args, "timeoutMs") ?? 30_000,
          maxBuffer: 1024 * 1024,
          encoding: "utf8",
        });
        return { exitCode: result.status ?? -1, stdout: result.stdout?.slice(0, 64 * 1024) ?? "", stderr: result.stderr?.slice(0, 64 * 1024) ?? "" };
      },
    },
  ];
}

/** OpenAI function-calling schemas for every tool. */
export function openAiTools(): { type: "function"; function: { name: string; description: string; parameters: Record<string, unknown> } }[] {
  return toolDefs().map((tool) => ({
    type: "function" as const,
    function: { name: tool.name, description: tool.description, parameters: tool.parameters },
  }));
}

/** Find, run and log one tool call. Failures are returned, never thrown. */
export async function executeTool(name: string, args: Record<string, unknown>, ctx: ToolContext): Promise<ToolOutcome> {
  const def = toolDefs().find((tool) => tool.name === name);
  if (!def) return { ok: false, output: `unknown tool ${name}` };
  try {
    const result = await def.run(args, ctx);
    const output = typeof result === "string" ? result : JSON.stringify(result);
    const seq = (result as { ledgerSeq?: number; overlaySeq?: number } | null)?.ledgerSeq ?? (result as { overlaySeq?: number } | null)?.overlaySeq;
    ctx.actions.append({ sessionId: ctx.sessionId, tool: name, args, ok: true, output: output.slice(0, 2000), ...(seq !== undefined ? { ledgerSeq: seq } : {}) });
    return { ok: true, output };
  } catch (error) {
    const output = error instanceof Error ? error.message : String(error);
    ctx.actions.append({ sessionId: ctx.sessionId, tool: name, args, ok: false, output });
    return { ok: false, output };
  }
}
