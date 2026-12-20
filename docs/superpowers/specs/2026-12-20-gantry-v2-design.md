# Gantry v2: a control surface and agent harness for Compact Mosaic

Date: 2026-12-20
Status: draft for approval
Author: principal engineer (agentic), on behalf of Sayed Arman
Supersedes: the Pi-RPC Gantry harness in `apps/gantry` (README: "browser frontend for a
forked Pi coding-agent harness")

## 1. Intent and why

The developer wants a harness they own and can actually use: full control of the Compact
Mosaic runtime from one browser surface, with an OpenCode-like agent experience on top.
The existing Gantry drives a third-party Pi engine over a JSONL RPC bridge; it cannot see
the Mind Image, methods, ledger, budget, senses or environments. This rebuild makes the
Compact Mosaic runtime the engine and Gantry its client.

## 2. Goals

1. Every meaningful `mosaic-cli` capability reachable from the browser: image lifecycle,
   assimilation (numeric and text), ask/apply, methods, ledger, ablate, draw, map and map
   image, senses, plan, measure, branches, budget/residency (read).
2. An OpenCode-like agent: streaming chat over an OpenAI-compatible endpoint, tool calls,
   permission prompts, sessions that persist and fork, command palette, model picker.
3. Typed, observable state: the UI shows what the runtime did, with structured events, not
   parsed console text.
4. Local-only, single-user, loopback, no cloud. Same constraints as the runtime.
5. Usable v1 in this work cycle; the rest staged.

## 3. Non-goals (v1)

- No multi-user, no authentication, no remote hosting.
- No MCP, plugins, LSP, formatters, terminal multiplexing or theme marketplace in v1.
- No Pi process, Pi extensions or Pi session files. That code is removed.
- No training, no weight updates.
- No reimplementation of the Mosaic runtime's algorithms in TypeScript; the harness calls the
  runtime.

## 4. Anti-goals

- A harness that shells out to `mosaic-cli` and scrapes human-readable stdout for state.
- A UI that can mutate a Mind Image without recording the action in a session log.
- Any silent fallback or implicit file access outside the declared workspace.
- Claiming OpenCode parity when the tool set is smaller.

## 5. Constraints

- Rust crates keep zero external dependencies (project convention). The control server uses
  `std::net` like the existing `progress` server.
- One user, one machine, Linux; loopback only.
- Existing conventions: protocol next to numbers, tests inline, ledger records for mutations.
- The harness is TypeScript/React (existing app), the control API is Rust.

## 6. Approaches considered

### A. Harness shells out to `mosaic-cli` (rejected)
The Node server spawns the existing CLI per action and parses text.
- Pro: no Rust changes, fastest to wire.
- Con: brittle parsing, no streaming, no shared state, no event model, no way to hold an
  open environment session. This is a demo, not a control surface.

### B. Typed loopback API in Rust + TypeScript harness (chosen)
Add a `serve` command to `mosaic-cli`: a small HTTP/JSON server on 127.0.0.1 that owns the
in-process runtime state (current image, environment process, sense pool) and emits events.
Gantry's Node server hosts the UI, owns agent sessions and the LLM loop, and proxies the
runtime API.
- Pro: structured, streaming, testable, matches the project's server precedent, keeps the
  engine in Rust and the UX in TS.
- Con: real Rust work; two processes to run.

### C. Everything in Rust, including the agent loop and UI serving
- Pro: one binary, one language for the engine.
- Con: hand-written LLM client and agent loop in a zero-dependency Rust crate; slower to
  build; the UI is still React. Rejected for v1, revisit if the Node layer becomes a burden.

## 7. Architecture (chosen)

```
browser (React)  <-- fetch + SSE -->  gantry server (Node/TS)  <-- HTTP/JSON -->  mosaic-cli serve (Rust)
                                          |                                        |
                                          +-- session store (JSONL)                 +-- MindImage, BranchStore
                                          +-- agent loop (OpenAI-compatible)        +-- MiniGrid child process
                                          +-- permission broker                    +-- SensePool
                                          +-- static UI                            +-- ResidencyTable / VramBudget
```

- `mosaic-cli serve --port 8644 --workspace <dir>`: the runtime API. One process, one active
  image, one environment session at a time. Every mutation appends to the image ledger and
  emits an event.
- Gantry Node (`apps/gantry/server`): serves the built UI, proxies `/runtime/*` to the Rust
  server, owns harness sessions (`apps/gantry/.gantry/sessions/*.jsonl`), runs the agent
  loop, and brokers permissions.
- The browser talks only to Gantry. The Rust API is loopback and also validates Host.

## 8. Runtime API (v1 surface)

All JSON. Errors: `{ok:false,error:{code,message,details}}`. Every response with side effects
includes a `ledgerSeq`.

```
GET  /api/health                    version, workspace, image loaded, env running
GET  /api/state                     runtime snapshot (image identity, methods, budget)
POST /api/image/open               {path}
POST /api/image/create             {path}
POST /api/image/save
POST /api/image/verify
GET  /api/image                    identity, compartments, facets, ledger, claims
POST /api/assimilate               {dataset, maxNodes?, minHeldOut?}
POST /api/assimilate-text          {dataset, maxOps?}
POST /api/ask                      {inputs:[f64]}
POST /api/apply-text               {input}
GET  /api/methods
GET  /api/ledger
POST /api/ablate                   {methods,queries,repeats,arities}
POST /api/draw                     {out}
POST /api/branch                   {op: fork|snapshot|rollback|evict, id, parent?}
GET  /api/branch
POST /api/env/open                 {envId,mapSize?,seed?}
POST /api/env/step                 {action}
POST /api/env/close
POST /api/env/map-image            {op: save|load|resume, image, compartment?}
POST /api/sense                    {kind,input,output?}
POST /api/plan                     {task,n?,dryRun?,confirm?}
POST /api/measure                  {command:[...]}
GET  /api/events                   SSE: image.changed, method.committed, ledger.appended,
                                   env.observation, sense.output, budget.refused,
                                   plan.step, terminal.output
```

v1 implements: health, state, image open/create/save/verify/get, assimilate, assimilate-text,
ask, apply-text, methods, ledger, ablate, draw, env open/step/close, map-image, events.
Staged next: branches, senses, plan, measure, budget mutation.

## 9. Harness sessions and agent loop

- Session = `{id, title, createdAt, forkedFrom?, messages[], workingDir, model}` stored as
  JSONL, append-only, replayable; fork copies a prefix.
- Message parts: `text`, `reasoning`, `tool_call`, `tool_result`, `error`.
- Agent loop: OpenAI-compatible chat completions with tool schemas; streams deltas; stops on
  tool call, executes through the permission broker, appends result, continues.
- Providers: any base URL + key from env (`GANTRY_BASE_URL`, `GANTRY_API_KEY`,
  `GANTRY_MODEL`), default `http://127.0.0.1:8081/v1` (local llama.cpp) with the granite
  model. Keys stay in the Node process, never in the browser.
- Tools in v1: `runtime_*` (the API operations above), `read_file`, `write_file`,
  `list_files`, `search_files`, `run_shell` (permission-gated). Workspace paths only,
  canonicalized, no symlink escape.
- Permissions: each tool declares `read | reversible | irreversible`; mutating runtime calls
  and shell are prompted unless a per-session allow is set; irreversible never auto-runs.
  This mirrors `mosaic-core::action`.

## 10. UI (OpenCode-like)

- Left rail: sessions (new, fork, switch, delete), workspace/image selector.
- Centre: transcript with parts, streaming, tool cards (arguments, result, diff), composer
  with model picker, slash commands, stop/abort.
- Right inspector (collapsible tabs): Mind Image tree, methods, ledger, budget/residency,
  environment map (ASCII/2D render), events.
- Command palette: every runtime action and session action.
- Status bar: runtime health, image identity, model, connection.
- Keyboard: leader/cmd palette, escape aborts, shortcuts documented in-app.
- Plain CSS token system like the existing app; no UI framework.

## 11. Security and safety

- Loopback bind only; Host allow-list; Origin check on upgrade/SSE; no CORS to other origins.
- Workspace root is canonicalized once; every path argument resolved under it (no `..`, no
  symlink escape). The API never accepts arbitrary paths for external files.
- Shell tool requires explicit permission; default dry-run for the plan tool.
- API keys only in the Node process environment; never logged, never in the browser.
- The runtime ledger records every image mutation; the harness session records every tool
  call.

## 12. Testing

- Rust: unit tests for the router, path validation, each handler over a temp image; protocol
  tests for SSE framing; a refusal test for budget.
- TS server: session store round-trip and fork; agent loop against a fake OpenAI server;
  permission broker; proxy error mapping; path sandbox tests.
- UI: reducer tests, palette, transcript rendering, dialog; axe accessibility.
- End-to-end: a script that starts `mosaic-cli serve` + gantry, runs an assimilate/ask session
  against a temp image, asserts the ledger and the UI event feed.

## 13. Stages

| Stage | Deliverable | Exit |
|---|---|---|
| 0 | Design approved; plan written | this document approved |
| 1 | Rust `serve` with image/assimilate/ask/text/methods/ledger + SSE | API tests pass |
| 2 | Gantry server: proxy, sessions, agent loop, permissions | fake-provider integration test |
| 3 | UI rebuild: transcript, composer, palette, image inspector | UI tests + manual demo |
| 4 | Env/map, senses, draw, ablate, branches | per-feature tests |
| 5 | Docs, demo script, cleanup of the Pi code | README rewritten, Pi removed |

## 14. Risks

- Rust HTTP server scope creep: keep it one module with a small router and no async.
- Two-process setup: a single `scripts/dev.sh` starts both.
- Agent quality with the 1.46B local model: the UI must remain useful without an agent
  (direct commands), so the harness does not depend on model tool-use quality.
- Session/image consistency: one active image per runtime; the UI names it everywhere.

## 15. Builder-check resolutions (2026-12-20)

The fresh builder review raised nine questions. All were resolved from the stated intent;
none needed the developer.

1. **Workspace vs runtime root.** `serve` runs from the repository root, because organs,
   scripts and models are repo-relative. `--workspace` defaults to the repo root and bounds
   every user-supplied path; a session's `workingDir` must resolve under it. v1 has one
   fixed workspace per server process (no live workspace switching).
2. **Env session and map-image.** `env/open` starts MiniGrid plus an in-process
   `SpatialMemory` (size `mapSize`, default 32) and the same observation loop as `MapPolicy`.
   `env/step` steps the environment and updates the map; the reply carries observation and a
   map digest. `map-image save` writes the live map as a Belief facet into the active image;
   `load` replaces the live map; `resume` runs one bounded episode with the loaded map and
   streams step events (cancel by `env/close`). `env/close` kills the child process.
3. **Action classes.**
   - read: health, state, image get, methods, ledger, branch get, ablate, map render.
   - reversible: assimilate, assimilate-text, draw, sense, env open/step/close, branch
     fork/snapshot/rollback.
   - irreversible: image open (replaces the active image), branch evict, measure, shell, plan
     confirm.
   A per-session "allow reversible" grant is possible; irreversible actions always prompt;
   shell and measure prompt on every call. The UI offers branch-before-mutate.
4. **Persistence.** Write-through: every image mutation goes through
   `journal::save_durable` (journal, atomic save, truncate), matching the project's durable
   write policy. `/api/image/save` forces a durable save and returns the version. No dirty
   state exists. `/api/image/save` is refused while a memory branch is active.
5. **Logging of direct UI actions.** Every runtime call, from the UI or the agent, appends to
   `apps/gantry/.gantry/actions.jsonl`: `{ts, sessionId?, tool, args, result, ledgerSeq,
   actionId}`. Session transcripts reference `actionId`. The UI may act with no open
   session; the action log is still the record.
6. **Active branch model.** Runtime state is `{ store: BranchStore, active: Base | Branch(id) }`.
   Reads use `view(active)`. Mutations on a branch write only the overlay; the base ledger is
   untouched; branch responses return `overlaySeq`. `/api/image/save` is refused on a branch.
   Switching active, fork, snapshot, rollback and evict are explicit.
7. **Plan.** Not exposed in v1. When added in stage 4, its registry is the same runtime tools
   as the harness, and every step passes the same permission broker; workspace base dir;
   dry-run by default.
8. **Ablate.** `POST /api/ablate {mode:"image"|"synthetic", methods?, queries, repeats,
   arities?}`. Image mode (default) ablates the active view's method set; synthetic mode
   reproduces the paper's CLI ablation.
9. **Budget/residency.** `serve --vram-mib` (default: `nvidia-smi` probe like `doctor`, else
   2048) and `--reserve-mib` (default 64). `ResidencyTable` starts empty and changes only
   through explicit `POST /api/resource/admit` / `release`; a refusal emits `budget.refused`.
   The inspector is otherwise read-only.

## 16. Left to the builder

- Exact SSE framing, heartbeat and reconnect with `Last-Event-ID`.
- How the environment map is rendered (ASCII from the runtime vs a 2D grid in React).
- JSON schema details and error codes per endpoint.
- Whether `feed` is exposed in v1 (currently stage 4).
