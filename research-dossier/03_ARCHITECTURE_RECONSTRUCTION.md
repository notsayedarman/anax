# 03 - Architecture reconstruction

Reconstructed from source, not from the project's own diagram. All paths are relative to the
repository root. The working tree is the evidence (see `evidence/verification_ledger.md`).

## 1. System architecture

```
                          +---------------------------+
                          |  User / shell / browser   |
                          +-------------+-------------+
                                        |
                   +--------------------+---------------------+
                   |                                          |
       +-----------v-----------+                  +-----------v-----------+
       | mosaic-cli          |                  | apps/ (outside cargo) |
       | CLI + loopback HTTP  |                  | companion (Tauri 3D)  |
       | controller           |                  | gantry (Pi UI)        |
       +--+--------+--------+--+                  | portfolio (static)   |
          |        |        |                     +-----------------------+
          |        |        +--> progress server (127.0.0.1)
          |        |
          |        +--> external processes: llama.cpp binaries, whisper.cpp,
          |             Kokoro TTS runner, uv -> MiniGrid, bwrap sandbox
          |
  +-------v------------------+        +-----------------------------+
  | mosaic-core (library)    |        | mosaic-env (library)        |
  | image, journal, chambers |        | MiniGrid line-protocol      |
  | assimilation, text       |        | spatial memory, world model |
  | routing, retrieval       |        | Q/linear/REINFORCE/R-max    |
  | branch, KV bookkeeping   |        | options, controller         |
  | residency, budget        |        +-------------+---------------+
  | senses, action, agent    |                      |
  | planner, metrics, draw   |                      | spawns
  | JEPA, GGUF reader        |                      v
  +-----------+--------------+            uv run python scripts/minigrid_bridge.py
              |
              | links at build time (build.rs, g++)
              v
  +----------------------------+
  | mosaic-kv (FFI adapter)    |  --> llama.cpp (tools/llama.cpp, local)
  | Rust <-> C shim <-> llama.h |
  +----------------------------+
```

Internal Rust dependency edges: `mosaic-cli -> {mosaic-core, mosaic-env}`;
`mosaic-kv` and `mosaic-core` have no internal dependencies; `mosaic-env` has none.
All four crates declare **zero external Rust dependencies** (`Cargo.toml` files verified).

## 2. Component inventory (module level)

`crates/mosaic-core/src/lib.rs` lists 21 modules. Grouped by role:

| Role | Modules | What they actually implement |
|---|---|---|
| Persistent knowledge | `image`, `journal`, `chambers`, `branch` | binary image, WAL replay, chamber taxonomy + claims, COW memory branches |
| Acquisition | `assimilate`, `text`, `experience` | expression synthesis, text-transform synthesis, feedback-driven re-induction |
| Use | `routing`, `retrieval`, `draw` | first-match routing, hierarchy ablation, SVG rendering of methods |
| Resource control | `budget`, `residency`, `senses`, `kv` | VRAM admission, placement state machine, sense pool, KV block bookkeeping |
| Action / agent | `action`, `agent`, `agent_loop`, `planner` | reversibility gate, tool registry, generic env loop, constrained plan execution |
| Perception / measurement | `metrics`, `gguf`, `jepa` | six clocks, GGUF v3 parser, ViT-S/16 forward pass |

`crates/mosaic-env/src` has 8 modules: `lib` (bridge + RNG + progress), `spatial` (map,
policy, descriptors, Monte Carlo, persistence), `world_model` (count/NN/hybrid/method
memory), `qlearning` (QTable, LinearQ), `rmax`, `options`, `policy_gradient` (REINFORCE),
`controller` (metacognitive scheduler).

`crates/mosaic-cli/src` has 7 modules behind a 53-line dispatch: `image_cmds`,
`env_cmds`, `feed_cmd`, `model_cmds`, `plan_cmd`, `sense_cmd`, `doctor`.

## 3. Data-flow diagrams

### 3.1 Dataset -> verified method -> answer

```
CSV rows --parse--> Example{inputs, output} --clean--> Dataset
   --group by arity--> per-arity rows --70/30 split--> (fit, held)
   --induce(fit)--> Expr  (enumerate by size, prune by probe signature,
                           accept first with pass_fit == 1)
   --verify--> held_out_pass >= 0.9 ? COMMIT : QUARANTINE
   --adopt--> Facet(kind=Procedure, verified, content=s-expression)
              + LedgerRecord(assimilate.commit | .quarantine)
   --save_atomic--> .mosaic   (optional journal: save_durable)
   --ask--> load image -> Router(first verified Procedure by arity) -> value
```

### 3.2 Text dataset -> text method

```
TSV "input<TAB>output" --split_text--> fit/held
   --induce_text(fit)--> TextMethod([TextOp...])  (BFS over op sequences,
                                                  behaviour-dedup per frontier)
   --held-out pass >= 0.9--> Skill facet in "methods/text" + ledger
   --apply-text--> TextMethod::parse(facet.content).apply(input)
```

### 3.3 Environment loop

```
Rust (mosaic-cli env_cmds / mosaic-core::agent_loop)
   |  reset <seed> / step <action> / close
   v
uv -> python scripts/minigrid_bridge.py -> gymnasium MiniGrid
   ^
   |  OBS <dir> <x> <y> <image bytes> <reward> <done> <mission>
Rust parses into Observation --observe--> SpatialMemory (allocentric map)
   --plan/policy--> action --step--> reward/done --record--> learners / metrics
   --map-image save--> Belief facet in .mosaic --map-image load/resume--> fresh process
```

### 3.4 Senses

```
SensePool.configure(kind, SenseSpec{runner, model, aux})
engage(kind)  (a heavy sense evicts the previous heavy one)
command(kind, input, output) -> argv -> Command::new -> external process
```

### 3.5 Tool plan

```
task + ToolRegistry --grammar_for/prompt_for--> GBNF + prompt
  --llama-cli--> "tool|input" lines --parse_plan(validate names)-->
  execute through action::gate(read | reversible | irreversible+confirm; dry-run)
  stops at first refusal
```

## 4. Execution lifecycle

### 4.1 Image save (non-durable)

1. `MindImage::encode`: serialize identity, policy, compartments, ledger; append FNV-1a checksum.
2. Write to `path.with_extension("mosaic.tmp.<pid>")`; `sync_all`.
3. If the path exists: rotate backups by policy (hard-link the live image to `.mosaic.old`,
   shifting older backups), then `rename(tmp, path)`.
4. Mark the backup read-only; fsync the parent directory.
5. A crash leaves either the old image or the new one at the live path, never a partial one.

### 4.2 Durable save / open

1. Append an encoded record (`MJRN`, length, checksum, payload) to `<image>.journal`; `sync_all`.
2. `save_atomic`.
3. Truncate (delete) the journal.
4. `open_durable`: scan the journal, resynchronize on magic after torn/corrupt records,
   keep the newest decodable record; load the image; the newer identity version wins.

### 4.3 Episode

`agent_loop::run` for `episodes`: `policy.begin(seed+i)`, `env.reset(seed+i)`, then
`act -> step -> record` until done or `max_steps`; success = positive terminal reward.

## 5. State-transition models

### 5.1 Residency (`residency.rs`)

```
            load_to_host             begin_transfer_to_device (budget checked)
 Library --------------> Host ------------------------------------> InTransfer{to_device}
    ^                      |                                                |
    | spill_to_library     |                                                | complete_transfer
    |                      |                                                v
    +----------------------+-------------------------------------------- Mirrored
                                                                          |      |
                                              drop_host_replica           |      | drop_device_replica
                                                                          v      v
                                                                       Device   Host
                                                                          |
                                                          begin_transfer_to_host
                                                                          v
                                                                 InTransfer{to_host}
```

Reads refuse in `Library` and `InTransfer`; writes refuse in `Library`, `InTransfer` and
`Mirrored` (ambiguous replica). Handles carry a generation; eviction and re-admission make old
handles stale.

### 5.2 KV branch (`kv.rs`)

`append` creates a block (ref 1); `fork` retains every block; `cow_write_last` clones the last
block, swaps it in, releases the old one; `snapshot` records the block list; `rollback`
releases current blocks, restores the snapshot, retains it; `evict` releases all. A block is
evictable/spillable only at reference count zero. `LayeredBranch` repeats this per transformer
layer and exposes `committed_len = min over layers`.

### 5.3 Memory branch (`branch.rs`)

`fork` materializes the ancestor overlay (snapshot semantics); `write` appends to the overlay;
`snapshot` makes it read-only; `rollback` restores the fork-time overlay; `evict` refuses while
a child names the branch as parent. All branches share the base identity.

## 6. Important algorithms (pseudocode)

```
induce(rows, arity, max_nodes):
  probes = rows[0..3].inputs + two asymmetric synthetic vectors
  consts = {0,1,2} + values from rows[0..8] (inputs and outputs), sorted, deduped, trunc 12
  prev = []
  for size in 1..=max_nodes:
     level = size == 1 ? [Var(0..arity)] + [Const(c)] :
             [op(a,b) for left_size in 1..size-1
                       for a in prev[left_size-1]
                       for b in prev[size-1-left_size-1]
                       for op in {Add,Sub,Mul,Div}]
     if any e in level has pass_rate(e, rows) == 1: return e   # full level checked first
     level = one representative per probe signature
     prev.push(level)
  return None
```

```
route(inputs):
  for facet in stable compartment/facet order:
     if facet.verified and facet.kind == Procedure and parse(facet.content) = e:
        if arity(e) == len(inputs) and e(inputs) is defined: return value
```

```
residency.begin_transfer_to_device(h):
  require state(h) == Host
  require used_vram + mib(h) <= total - reserve   else refuse, state unchanged
  state(h) = InTransfer{to_device}
```

## 7. Dependency map

| Dependency | Kind | Actually used for |
|---|---|---|
| llama.cpp binaries (`llama-cli`, `llama-server`, `llama-bench`, `llama-perplexity`, `llama-mtmd-cli`, `llama-tts`) | local, gitignored | generation, benchmarks, senses, planner |
| `libllama`/`libggml` via C shim | linked at build | KV state save/restore tests |
| GGUF models in `models/` | local, gitignored | generator, vision, speech, JEPA, hearing |
| `uv` + Python 3.12 + `minigrid`/`gymnasium` | external | environment bridge |
| `datasets` (HF) via `uv --with` | external | benchmark probes |
| `whisper.cpp`, Kokoro runner | local | hearing/speech |
| `bwrap` | system | HumanEval sandbox |
| Docker | optional | SWE-bench harness |
| Node/npm | dev only | `apps/` frontends |

No Rust crate depends on any of these at compile time except `mosaic-kv`, which links the
local llama.cpp build (its tests skip when the model or build is absent).

## 8. Computational resource analysis

- Code: 14,305 lines Rust/C++ in `crates/` (core 6,691; env 3,766; cli 3,443; kv 262),
  plus 1,468 Python and 8,043 TypeScript.
- Tests: 226 passing (core 126, env 91, cli 7, kv 2) at audit time.
- Storage: Mind Image examples are 7.6 KB and 40 KB; a llama.cpp KV state is 58.1 MB at
  512-token context (project measurement), which makes SSD spill meaningful.
- VRAM: measured generator peak 1712 MiB, eight-organ pool 1967 MiB of 2048 MiB.
- Runtime cost of the central mechanisms: induction is exponential in expression size
  (bounded by `max_nodes`); routing is linear in method count; arity filtering reduces it
  to the arity class; KV save/restore copies the whole sequence state; the spatial policy
  is polynomial per step (BFS) plus `rollouts x depth` for Monte Carlo.

## 9. The central distinctive mechanism

Not any single module. The distinctive element is the **closed loop from verified induction
to a checksummed, branchable, provenance-carrying image that can answer after the source is
removed, under an explicit VRAM budget**. Every individual ingredient has prior art
(enumerative synthesis, held-out validation, model containers, KV caching, state machines).
The loop and its measurement discipline are what this repository actually built.
