import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync, appendFileSync } from "node:fs";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import type { AgentPart, SessionMeta, SessionRecord } from "../shared/protocol.ts";

const ID = /^[A-Za-z0-9_-]+$/;

/**
 * Append-only JSONL session store. One file per session: a metadata line,
 * then one line per part. A fork copies the metadata and a prefix of parts.
 */
export class SessionStore {
  private dir: string;

  constructor(dir: string) {
    this.dir = dir;
  }

  private ensure(): void {
    mkdirSync(this.dir, { recursive: true });
  }

  private path(id: string): string {
    if (!ID.test(id)) throw new Error(`invalid session id: ${id}`);
    return join(this.dir, `${id}.jsonl`);
  }

  create(title = "New session", forkedFrom?: string): SessionMeta {
    this.ensure();
    const meta: SessionMeta = {
      id: `ses_${randomUUID().replaceAll("-", "")}`,
      title,
      createdAt: new Date().toISOString(),
      ...(forkedFrom ? { forkedFrom } : {}),
    };
    writeFileSync(this.path(meta.id), `${JSON.stringify({ type: "meta", meta })}\n`);
    return meta;
  }

  list(): SessionMeta[] {
    if (!existsSync(this.dir)) return [];
    const metas: SessionMeta[] = [];
    for (const name of readdirSync(this.dir)) {
      if (!name.endsWith(".jsonl")) continue;
      try {
        const first = readFileSync(join(this.dir, name), "utf8").split("\n")[0];
        const parsed = JSON.parse(first) as { type?: string; meta?: SessionMeta };
        if (parsed.type === "meta" && parsed.meta) metas.push(parsed.meta);
      } catch {
        // A corrupt session file is skipped, not fatal.
      }
    }
    return metas.sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  }

  get(id: string): SessionRecord {
    const lines = readFileSync(this.path(id), "utf8").split("\n").filter(Boolean);
    let meta: SessionMeta | undefined;
    const parts: AgentPart[] = [];
    for (const line of lines) {
      const record = JSON.parse(line) as
        | { type: "meta"; meta: SessionMeta }
        | { type: "part"; part: AgentPart };
      if (record.type === "meta") meta = record.meta;
      else if (record.type === "part") parts.push(record.part);
    }
    if (!meta) throw new Error(`session ${id} has no metadata`);
    return { meta, parts };
  }

  append(id: string, part: AgentPart): void {
    this.path(id); // validates the id
    appendFileSync(this.path(id), `${JSON.stringify({ type: "part", part })}\n`);
  }

  /** Copy a session (metadata + parts up to `at`) under a new id. */
  fork(id: string, at?: number): SessionMeta {
    const source = this.get(id);
    const meta = this.create(`${source.meta.title} (fork)`, id);
    for (const part of source.parts.slice(0, at ?? source.parts.length)) {
      this.append(meta.id, part);
    }
    return meta;
  }

  title(id: string, title: string): SessionMeta {
    const record = this.get(id);
    const meta = { ...record.meta, title };
    const body = [`${JSON.stringify({ type: "meta", meta })}`]
      .concat(record.parts.map((part) => JSON.stringify({ type: "part", part })))
      .join("\n");
    writeFileSync(this.path(id), `${body}\n`);
    return meta;
  }
}
