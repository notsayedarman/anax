# 10 - Implementation audit

Scope: all four Rust crates, the Python bridge and evaluation harnesses, the shell measurement
scripts sampled, and the documentation claims they support. Method: direct full reads of
every `mosaic-core` module, all `mosaic-kv` files, all seven CLI modules and a delegated full
read of `mosaic-env` (whose key findings were re-checked first-hand). Build and test commands
were executed. No project file was modified.

## 1. Build and test state

| Check | Result |
|---|---|
| `cargo test -p mosaic-core` | 126 passed |
| `cargo test -p mosaic-env` | 91 passed |
| `cargo test -p mosaic-cli` | 7 passed |
| `cargo test --workspace` (KV integration, real GGUF) | 2 passed: bit-exact restore, independent forks |
| `cargo clippy --workspace --all-targets` | 3 warnings; fails under `-D warnings` |
| External Rust dependencies | none in all four crates |
| Edition / toolchain | 2024 (let-chains); current toolchain required |
| Working tree | HEAD `e35475d` plus 19 modified files (938 insertions) and untracked files, including `crates/mosaic-env/src/rmax.rs`, `AGENTS.md`, `.opencode/`, `apps/gantry/`, `apps/portfolio/` and `docs/superpowers/` |

The KV integration tests ran against `models/granite-4.0-h-1b-Q4_K_M.gguf` and the local
llama.cpp build, so the central exactness claim is verified, not skipped.

## 2. `mosaic-core` (6,691 lines, 21 modules)

**Strong.** `image.rs`, `journal.rs`, `kv.rs`, `residency.rs` and `budget.rs` are small,
defensive and well tested. The image reader bounds every length and count, validates the
checksum first, then the ledger chain, and rejects trailing bytes. The journal resynchronizes
on magic and distinguishes a torn tail from an integrity error. `KvStore`/`LayeredBranch`
maintain their refcount and committed-length invariants with tests. The residency table
refuses conflicting access with a named state and leaves state unchanged on budget refusal.

**Findings (ordered):**

1. *Provenance is not authentication.* FNV-1a is non-cryptographic and unkeyed; the ledger
   can be recomputed by anyone who can rewrite the file. Documented as a shortcut.
2. *Compartments are a flat `BTreeMap<String, Vec<Facet>>`.* The "nested namespaces" are
   path strings. Chamber taxonomy is enforced by helper functions only. Documented.
3. *Branches clone overlays.* Facet-level COW is semantic, not structural sharing.
4. *KV bookkeeping is not integrated.* It is a tested abstraction with no attention-kernel
   or serving loop behind it. COW copies the payload.
5. *Residency/budget is policy only.* `mib` is caller-supplied; nothing allocates GPU memory.
6. *Senses are argv builders.* Model quality and pooling are external.
7. *JEPA is a frozen forward pass.* Correct ViT-S/16 math, deterministic with the real GGUF,
   but no training objective.
8. *Assimilation is narrow but real.* Exponential enumeration bounded by `max_nodes`,
   heuristic equivalence pruning (sound for the same-size level because the full level is
   checked before pruning), a 0.9 held-out gate that is an exact-fit gate below 10 held rows,
   and a deterministic interleaved split.
9. *Experience loop has no CLI path.* Its evidence is unit tests only.
10. *Metrics* defines six clocks; only one is filled by `measure`.

## 3. `mosaic-env` (3,766 lines, 8 modules)

Full read by the specialist subagent, key claims re-checked first-hand.

**Strong.** World models (count, kNN, hybrid), method-memory induction, Q-table, linear Q,
REINFORCE, R-max and the controller are implemented and unit-tested (91 tests). The MiniGrid
bridge is a real subprocess boundary.

**Findings:**

1. *Descriptor geometry bug (high).* `region_descriptor` samples around the view centre
   `(width/2, height/2)` while MiniGrid places the agent at `(width/2, height-1)`. The best
   world-model numbers (hybrid 0.931) use this descriptor, so they measure a patch ahead of
   the agent. Verified first-hand.
2. *Transposed indexing (medium).* `slot_descriptor` reads `[y*width+x]` while the rest of
   the codebase and MiniGrid use `[x*height+y]`.
3. *`SpatialMemory::decode` hazards (medium).* Unbounded `size` allocation, `width*height`
   overflow can wrap, pose not bounds-checked, object ids unchecked.
4. *Untested process driver and untested map policy.* `MiniGrid` has no timeout on
   `read_line`; `MapPolicy` lives in the CLI with zero tests.
5. *Flat Monte Carlo, not UCB-MCTS.* Only 60/20 defaults, three primitive root actions,
   reset memory each call, fires after 20 idle steps.
6. *Options module is partial.* It provides helpers and constants; option policies and the
   semi-MDP loop live inline in the CLI.
7. *R-max assumes explicit states.* Hashed aliased observations violate the optimism
   theorem's premise; its failure is not evidence against R-max itself.
8. *RNG mismatch.* Documented xorshift64* but implemented xorshift64; seed 0 remapped;
   modulo bias.
9. *Bridge conflates truncation with termination*, biasing bootstrap targets.

## 4. `mosaic-cli` (3,443 lines, 7 modules)

**Strong.** The dispatch covers every documented command. `image`, `assimilate`,
`assimilate-text`, `apply-text`, `ask`, `draw`, `ablate`, `ablate-image` and `map-image` are
real and were exercised (image/ablate/map-image in this audit; assimilation in `/tmp`).
`feed` writes progress state atomically and serves it on loopback with a Host allow-list
that blocks DNS-rebinding pages. The API key is read from the environment and passed to curl
over stdin, never argv or disk. `measure` attributes RSS and VRAM to the command's process
tree via `/proc` and `nvidia-smi` compute-app rows.

**Findings:**

1. *`feed --llm` verifies on the rows it showed the model* (commit at 0.9), unlike local
  assimilation's held-out split. The external endpoint also receives dataset rows (egress).
2. *`plan` sandbox is lexical.* `sandbox_path` rejects absolute paths and `..` but not
  symlinks inside the base directory; tools run in-process, not under bubblewrap. Low risk
  for the read/note/purge tool set, worth stating.
2. *`env_cmds.rs` is 1,825 lines* with the map policy embedded and untested; `map-image`
  decode inherits the spatial decode hazards.
3. *`progress` server* handles one request at a time with a 2 s read timeout; acceptable for
   loopback, not hardened for a hostile local user.
4. *Doctor/budget* are simple and correct; `budget` reads the GPU total from `nvidia-smi`.

## 5. `mosaic-kv` (262 lines)

The C shim keeps `llama.h` types on the C++ side; Rust holds opaque pointers. The unsafe
surface is small and documented. `tokenize` handles the negative-capacity protocol. State
save/restore copies the full sequence state (no COW) - acceptable at 58 MB/512 tokens.
Integration tests skip cleanly when the model or build is absent. Verified with the real
model in this audit.

## 6. Python layer

The bridging and evaluation scripts are honest probes: one llama-cli process per item, raw
outputs stored, protocol written next to the numbers, temperature 0. Weaknesses: heuristic
answer extraction, small n, no confidence intervals, and the ARC-AGI grid parser is
format-sensitive. The HumanEval sandbox uses bubblewrap with no network, read-only root and a
10 s timeout - a real sandbox, not a proof.

## 7. Documentation versus implementation

| Document claim | Code reality | Severity |
|---|---|---|
| "Hierarchical organization reduces lookup" | Arity filter; explicit index matches exactly | Medium - the paper now concedes it |
| `BELIEF-PLANNER.md`: 200 rollouts, depth 30, UCB | 60/20 defaults, no tree, no UCB | Medium |
| `BELIEF-PLANNER.md`: stage 1 reverted | Code retained behind `--frontier-gain` | Low |
| `LEARNER-DESIGN.md`: controller needs a revisit term | Already implemented | Low (stale doc) |
| "Region descriptor around the agent" | Centred on the view centre | High |
| "2 GiB enforced" | Policy table not wired to allocations; 81 MiB headroom | Medium |
| "Full organ set" | Eight organs measured; reranker needed a server | Low-medium |
| "Six clocks per action" | Record type exists; `measure` fills one | Low |
| "Companion app" | Separate Tauri/React product, not part of the runtime | Scope note |

## 8. Overall assessment

The core is trustworthy engineering for its scale: defensive parsers, explicit state
machines, no dependencies, extensive inline tests, and a strong habit of recording negatives.
The weakest points are not in the Rust core but where claims outrun integration: the VRAM
budget is not wired to real allocation, the KV abstraction is not in a serving loop, the
region descriptor is mis-centred, and the environment policy is large and untested. The
uncommitted working tree is a reproducibility problem, not a correctness one.

Quality rating by component:

| Component | Rating |
|---|---|
| Image/journal/ledger | High |
| KV adapter and bookkeeping | High (with scope caveat) |
| Residency/budget | High as a state machine, medium as an end-to-end guarantee |
| Assimilation/text | Medium-high for narrow languages |
| Routing/retrieval | High, but the research conclusion is negative |
| Spatial/world models/learners | Medium: implemented, partially buggy, mostly negative results |
| CLI map policy | Medium-low: large, untested heuristics |
| Documentation accuracy | Medium: honest overall, several stale or overstated claims |
