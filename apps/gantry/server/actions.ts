import { appendFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { dirname } from "node:path";
import type { ActionEntry } from "../shared/protocol.ts";

/**
 * Append-only record of every runtime action taken by the UI or the agent.
 * One JSONL line per action, with a monotonic id.
 */
export class ActionLog {
  private counter = 0;
  private path: string;

  constructor(path: string) {
    this.path = path;
    mkdirSync(dirname(path), { recursive: true });
    // Continue numbering across restarts so ids stay unique.
    if (existsSync(path)) {
      this.counter = readFileSync(path, "utf8").split("\n").filter(Boolean).length;
    }
  }

  append(entry: Omit<ActionEntry, "id" | "ts">): ActionEntry {
    this.counter += 1;
    const full: ActionEntry = {
      id: `act_${Date.now().toString(36)}_${this.counter}`,
      ts: new Date().toISOString(),
      ...entry,
    };
    appendFileSync(this.path, `${JSON.stringify(full)}\n`);
    return full;
  }

  list(limit = 200): ActionEntry[] {
    if (!existsSync(this.path)) return [];
    const lines = readFileSync(this.path, "utf8").split("\n").filter(Boolean);
    return lines
      .slice(-limit)
      .map((line) => JSON.parse(line) as ActionEntry)
      .reverse();
  }
}
