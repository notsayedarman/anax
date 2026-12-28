# 01 - Project identity

Evidence basis: working tree of `/home/raze/Projects/Compact Mossaic` on branch
`audit-fixes-20261218`, parent `master`, HEAD `e35475d` (2026-12-19) plus 19 modified files
(938 insertions, 204 deletions) that are not committed. Verified by direct file inspection,
two full crate reads, `cargo test`, `cargo clippy`, and runs of the CLI. The project names
itself "Compact Mosaic"; this document deliberately describes what it does before using a
name.

## What the artifact is, functionally

A local, single-user AI runtime written in Rust (14,305 lines of Rust and C++ in
`crates/`), with a Python evaluation and environment layer (`scripts/`, 1,468 lines) and
three TypeScript applications (`apps/`, 8,043 lines, excluded from the Cargo workspace).
It has four Rust crates and zero external Rust dependencies.

Its central data structure is a **versioned binary container** (`.mosaic`) that holds:

- one identity `(mind_id, version)`,
- a retention policy,
- path-namespaced compartments of typed records ("facets": Skill, Belief, Policy,
  Procedure, each with id, name, text content and a verified flag),
- an append-only, hash-chained ledger of operations.

A separate **journal** provides write-ahead durability: the new image is appended and
fsynced, the image is saved atomically, then the journal is truncated; replay tolerates a
torn tail.

On top of that container the runtime provides:

1. **Induction ("assimilation")**: from example rows, enumerate small executable methods
   (arithmetic expressions over variables/constants; short pipelines of string
   transforms), ordered smallest-first (MDL), pruned by observational equivalence on
   probe inputs; verify on a deterministic 70/30 held-out split; commit at a held-out pass
   rate >= 0.9, otherwise quarantine with a ledger record.
2. **Deterministic routing**: answer a query with the first verified procedure in stable
   image order whose arity matches and whose evaluation is defined.
3. **Arity-partitioned lookup**: an ablation compares a flat scan against filtering by the
   query's arity, with a prebuilt arity index as the fair baseline.
4. **Memory branching**: facet-level copy-on-write overlays with snapshot, rollback and
   eviction under one shared identity; and a KV block store with reference counting,
   copy-on-write, spill/reload, a per-layer committed-length invariant and generation
   counters.
5. **Residency and budget**: an explicit state machine (Library, Host, Device, Mirrored,
   InTransfer) with a VRAM admission check before transfer, no implicit copies, and
   generation-checked handles that fail closed.
6. **Senses as pooled processes**: text, vision, hearing and speech runners, with at most
   one heavy sense engaged.
7. **Reversibility-gated action**: tools declare read/reversible/irreversible; dry runs
   execute nothing; a plan stops at the first refusal.
8. **Environment interface**: a line-protocol bridge to MiniGrid (Python subprocess), an
   allocentric spatial memory with BFS planning, frontier exploration, descriptors, a
   flat Monte Carlo action selector, persistence as a Belief facet, and several learners
   (tabular Q, linear Q, REINFORCE, R-max, options) with a metacognitive task scheduler.

## Four levels of explanation

### Intuitive

It is a notebook that learns rules from examples, checks the rules against examples it
withheld, and keeps only the ones that pass. The notebook is a single checksummed file that
can be copied, branched and reloaded. A small local language model supplies language
ability, while the notebook supplies the learned skills. It is built to run on a laptop GPU
with about 2 GiB of video memory.

### Computer science

A persistent, versioned, bounded-deserialization store of typed records plus a linear
provenance chain; a WAL-style journal over atomic rename; a reference-counted block store
with COW; a state-machine resource allocator; a process pool; an external environment
adapter; and an inductive program synthesizer over a small expression grammar with
equivalence-class pruning and validation-based admission. Routing is a deterministic
first-match interpreter. The learning components are tabular/linear RL and count-based
world models. The language model is an external organ (llama.cpp/GGUF), not part of the
core.

### Mathematical

Let an image be
`I = (mind_id, v, policy, F: Path -> [Facet], L: [LedgerRecord], c)` with
`Facet = (id, kind, name, content, verified)` and
`LedgerRecord_i = (i, op_i, detail_i, h_{i-1}, h_i)`,
`h_i = H(h_{i-1}, i, op_i, detail_i)`, `h_{-1} = 0`, `c = H(body)` for a 64-bit non-cryptographic
hash `H` (FNV-1a). Decoding enforces bounds on every length and count, checks `c`, and
checks the chain.

Method induction searches the expression space `E_n` of size-`n` trees:
`e* = argmin_n { e in E_n : pass_fit(e) = 1 and pass_held(e) >= theta }`,
with `pass_S(e) = |{(x,y) in S : |e(x)-y| < 1e-9}| / |S|` and `theta = 0.9`.
Equivalence pruning keeps one representative per signature
`sig(e) = (e(p_1), ..., e(p_k))` on probe inputs `p_j`. Routing is
`r(x) = e_j` for the first `j` with `arity(e_j) = |x|` and `e_j(x)` defined. For `M`
methods split over `A` arity classes, flat evaluation counts `M` in the worst case while
arity filtering counts `|M_{|x|}|`; the expected ratio is bounded by `A` and measured
between 1.0 and 4.53 depending on the arity distribution and early stopping.

KV invariants: for layer lengths `len_l`, committed length is `min_l len_l`; a block is
evictable only at reference count zero; `used_vram = sum_{r in VRAM-using} mib(r)` must
satisfy `used_vram + mib(new) <= total - reserve` before transfer.

### Research level

The artifact is an experiment in **memory-centric learning under a fixed weight budget**:
can a system acquire, verify, persist and reuse executable knowledge without gradient
updates to its base model, and does explicit structure (arity partitioning, provenance,
verification) buy measurable benefits over unstructured storage? The evidence so far is
mixed and mostly negative for the learning side, positive for the plumbing side
(source-removal answering, reload identity, KV restore exactness, 2 GiB pooling). It is not
a new neural architecture and does not claim to be one.

## What it is not

- Not a new transformer or neural architecture. The language model is a stock 1.46B GGUF
  model run by llama.cpp.
- Not a trained model. No weights are updated in this run; the only "learning" is memory,
  tables and small program libraries.
- Not a validated cognitive architecture. Memory-type names (working, episodic, semantic,
  procedural) are functional inspiration, not a biological claim.
- Not a frontier-capability system. Benchmark probes on the 1.46B organ are weak and
  explicitly labelled probes.

## Evidence state

| Aspect | State |
|---|---|
| Rust core, image format, journal, ledger, routing | Verified implementation with tests |
| Numeric and text assimilation, source-removal answering | Verified implementation; reproduced first-hand during this audit |
| KV state branching over llama.cpp | Verified implementation; integration tests pass with the real model |
| Residency/budget | Verified implementation and unit tests; not wired to real GPU transfers |
| 2 GiB envelope | Measured probe: generator 1712 MiB; eight-organ pool 1967 MiB, 81 MiB headroom |
| Hierarchical lookup advantage | Deterministic evaluation-count effect of arity partitioning; an explicit arity index matches it |
| Open-ended learner | Prototype; negative results dominate; no working alternative to exact memory |
| Multi-room spatial policy | Partial success (0.367-0.722); failure analysis says exploration/access gaps |
| Benchmarks on the base model | Small probes (5-40 items), deterministic repeats, one machine |
| Paper | Draft, honest about limits, not peer reviewed |
