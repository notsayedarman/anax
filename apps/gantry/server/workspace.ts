/** Workspace sandbox shared by the harness tools and their tests. */
import { existsSync, realpathSync } from "node:fs";
import { isAbsolute, join, normalize, sep } from "node:path";

/**
 * Resolve `raw` under `workspace`. Refuses absolute paths, `..`, and existing
 * symlinks that escape the workspace (the same rule as the Rust runtime).
 */
export function workspacePath(workspace: string, raw: string): string {
  if (!raw || !raw.trim()) throw new Error("path is empty");
  if (isAbsolute(raw)) throw new Error("path must be relative to the workspace");
  const normalized = normalize(raw);
  if (normalized === ".." || normalized.startsWith(`..${sep}`)) {
    throw new Error("path must not contain '..'");
  }
  const root = realpathSync(workspace);
  const joined = join(root, normalized);
  if (existsSync(joined)) {
    const real = realpathSync(joined);
    if (real !== root && !real.startsWith(root + sep)) throw new Error("path escapes the workspace");
    return real;
  }
  const parent = realpathSync(join(joined, ".."));
  if (parent !== root && !parent.startsWith(root + sep)) throw new Error("path escapes the workspace");
  return join(parent, normalized.split(sep).pop()!);
}
