# Gantry

A local browser harness and control surface for [Compact Mosaic](../../README.md), the
memory-centric AI runtime in this repository.

Gantry gives you one place to drive the runtime: chat with an agent that can call runtime
tools, inspect the Mind Image and ledger, run environments, and watch events - all on
loopback, single user, no cloud.

```
browser (React)
   |  fetch + SSE
   v
Gantry server (Node/TS, 127.0.0.1:8645)
   |-- sessions (JSONL), action log, permission broker
   |-- agent loop  --> any OpenAI-compatible provider (default: local llama.cpp)
   v
mosaic-cli serve (Rust, 127.0.0.1:8644)
   |-- Mind Image / branches / VRAM budget
   |-- MiniGrid child process, sense pool
```

## Requirements

- Node.js with TypeScript type stripping (tested on v26.15.0).
- The Rust toolchain, for the runtime: `cargo build -p mosaic-cli` from the repository root.
- Optional: a local `llama-server` (or another OpenAI-compatible endpoint) for the agent.
  Without one, sessions still work as a runtime console; only the chat agent needs a model.

## Run

From the repository root:

```bash
# 1. the runtime API
cargo run -p mosaic-cli -- serve --port 8644 --workspace .

# 2. the harness (another terminal, from apps/gantry)
npm install
npm run build         # or: npm run dev for Vite on :5175
npm start             # serves dist + API on http://127.0.0.1:8645
```

Open <http://127.0.0.1:8645>.

For the agent, point Gantry at a provider before `npm start`:

```bash
# local llama.cpp server, from the repository root
tools/llama.cpp/build/bin/llama-server -m models/granite-4.0-h-1b-Q4_K_M.gguf \
  --host 127.0.0.1 --port 8081 -c 16384 -ngl 0 -t 4

GANTRY_BASE_URL=http://127.0.0.1:8081/v1 \
GANTRY_MODEL=granite-4.0-h-1b \
npm start
```

`GANTRY_API_KEY` is read from the environment by the Node process and is never sent to the
browser. `GANTRY_RUNTIME_URL` overrides the runtime address (default
`http://127.0.0.1:8644`), `GANTRY_CWD` the workspace, `GANTRY_PORT` the harness port.

## What you can do

- **Chat**: the agent sees runtime and workspace tools, explains what it did, and cites
  ledger numbers. Irreversible calls (opening another image, writing files, shell) always
  ask first; reversible calls can be allowed for the session.
- **Sessions**: create, switch and fork. Stored as JSONL under `.gantry/sessions/`.
- **Inspector**: image, methods, ledger, VRAM budget, actions and the event feed.
- **Runtime console**: every runtime action is also available as a tool, so you can ask
  "assimilate data/arith.csv and then ask 3,9" without a model in the loop.

## Runtime API

`mosaic-cli serve` exposes a loopback JSON API (`/api/...`) with an SSE feed
(`/api/events`). The Gantry server proxies it under `/runtime/api/...`. Endpoints:
health, state, image open/create/save/verify/get, assimilate (numeric and text), ask,
apply-text, methods, ledger, ablate, draw, env open/step/close/map-image, sense, branch
operations and VRAM admit/release. Mutations are durable (journal + atomic save) and
ledgered; memory branches are an explicit active view and can never be saved over the base.

## Security

- Loopback binds only; the Host header must name the server (DNS-rebinding guard).
- Tool paths resolve under the workspace; `..`, absolute paths and symlink escapes are
  refused.
- Permissions mirror the runtime gate: read / reversible / irreversible. Dry runs execute
  nothing.
- API keys live only in the Node process environment.
- The shell tool runs real commands in the workspace, so it is always prompted.

## Tests

```bash
npm test              # vitest: server, reducer, UI, axe
npm run build         # tsc --noEmit + vite
node scripts/e2e.ts   # real runtime + harness: assimilate, ask, delete source, ask
```

The E2E needs `target/debug/mosaic-cli` to be built.

## Limits

- Single user, single workspace, no authentication beyond loopback.
- One active Mind Image and one environment session per runtime process.
- The plan/measure commands and the full CLI map policy are not exposed yet.
- The bundled model is a 1.46B GGUF; agent quality is bounded by it.
- The desktop companion in `apps/companion` is a separate app, not part of this harness.
