import type { PermissionDecision, PermissionRequest, ToolClass } from "../shared/protocol.ts";

export type PermissionOutcome = { decision: PermissionDecision; reason: string };

type Pending = {
  request: PermissionRequest;
  resolve: (outcome: PermissionOutcome) => void;
  timer: ReturnType<typeof setTimeout>;
};

/** Tool classes by name. Unknown tools are treated as irreversible. */
const CLASSES: Record<string, ToolClass> = {
  runtime_health: "read",
  runtime_state: "read",
  runtime_image: "read",
  runtime_methods: "read",
  runtime_ledger: "read",
  runtime_branch: "read",
  runtime_resource: "read",
  read_file: "read",
  list_files: "read",
  search_files: "read",
  runtime_assimilate: "reversible",
  runtime_assimilate_text: "reversible",
  runtime_ask: "reversible",
  runtime_apply_text: "reversible",
  runtime_ablate: "reversible",
  runtime_draw: "reversible",
  runtime_env_open: "reversible",
  runtime_env_step: "reversible",
  runtime_env_close: "reversible",
  runtime_map_image: "reversible",
  runtime_sense: "reversible",
  runtime_branch_op: "reversible",
  runtime_resource_admit: "reversible",
  runtime_resource_release: "reversible",
  runtime_image_create: "reversible",
  runtime_image_save: "reversible",
  runtime_image_verify: "reversible",
  runtime_image_open: "irreversible",
  write_file: "irreversible",
  run_shell: "irreversible",
};

export function classifyTool(tool: string): ToolClass {
  return CLASSES[tool] ?? "irreversible";
}

/**
 * Asks the UI for permission on mutating calls. Read calls pass; a class
 * allowed for the session passes; everything else waits for an explicit
 * decision or times out to deny.
 */
export class PermissionBroker {
  private pending = new Map<string, Pending>();
  private allowed = new Set<ToolClass>();
  private counter = 0;
  private emit: (request: PermissionRequest) => void;
  private timeoutMs: number;

  constructor(emit: (request: PermissionRequest) => void, timeoutMs = 5 * 60 * 1000) {
    this.emit = emit;
    this.timeoutMs = timeoutMs;
  }

  classify(tool: string): ToolClass {
    return classifyTool(tool);
  }

  allowForSession(cls: ToolClass): void {
    this.allowed.add(cls);
  }

  request(
    sessionId: string,
    tool: string,
    args: Record<string, unknown>,
  ): Promise<PermissionOutcome> {
    const cls = this.classify(tool);
    if (cls === "read" || this.allowed.has(cls)) {
      return Promise.resolve({ decision: "allow", reason: cls === "read" ? "read" : "session-allow" });
    }
    this.counter += 1;
    const id = `perm_${Date.now().toString(36)}_${this.counter}`;
    const request: PermissionRequest = { id, sessionId, tool, args, class: cls };
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        resolve({ decision: "deny", reason: "timeout" });
      }, this.timeoutMs);
      this.pending.set(id, { request, resolve, timer });
      this.emit(request);
    });
  }

  decide(id: string, decision: PermissionDecision, allowSession = false): boolean {
    const pending = this.pending.get(id);
    if (!pending) return false;
    clearTimeout(pending.timer);
    this.pending.delete(id);
    if (decision === "allow" && allowSession) this.allowed.add(pending.request.class);
    pending.resolve({ decision, reason: "user" });
    return true;
  }

  pendingRequests(): PermissionRequest[] {
    return [...this.pending.values()].map((p) => p.request);
  }
}
