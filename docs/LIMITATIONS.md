# Limitations

Status: M11. Every item is known and recorded rather than hidden.

## Capability

- Method induction covers numeric expressions and a v0 set of text transforms
  (`crates/xenarch-core/src/text.rs`). Richer text methods, string transformations and
  multi-step procedures are not implemented.
- The generator is a 1.46B local organ (granite-4.0-h-1b Q4). It is English-centric and weak
  on reasoning: MMLU 0.40, PIQA 0.475, HellaSwag 0.50. It is not a frontier model.
- Senses are small frozen models: SmolVLM-256M, Whisper base, Kokoro-82M, SigLIP2, Silero VAD.
  The vision check of the drawing organ is unreliable at 256M (it misread a formula sheet
  as a document).
- The reranker organ (Qwen3-Reranker-0.6B) only works through llama-server's /v1/rerank;
  llama-embedding's rank pooling returns degenerate scores.
- Method-memory line is closed: four schemes (byte masks, structural masks, learned metric,
  slot descriptor) did not beat the exact transition table on DoorKey.
- The learner is a prototype: Q-learning reaches 0.50 success on Empty-5x5 (return
  0.02 -> 0.47) but solves DoorKey 4 times in 2000 episodes. L2, L3 and L5 are killed by
  their own criteria; the controller starves hard tasks without a staleness term. R-max over
  the exact transition model (optimistic value iteration) hit its kill criterion: 0 successes
  in 300 episodes x 3 seeds on DoorKey-5x5 (`reports/learner-rmax-20261219-174648`). The
  learner line is closed.
- JEPA organs run through a Rust encoder CLI. They are not yet part of the pooled Runtime set.
- Multilingual support is a selection constraint, not a demonstrated capability yet.

## Measurement

- Benchmarks are probes: small samples (5-40 items). Ten rows have three runs (MMLU,
  HellaSwag, PIQA, ARC-Challenge, GSM8K, HumanEval, LongBench, LoCoMo, ARC-AGI, SVAMP) with
  spread 0.00 because decoding is deterministic; the rest are single-run probes
  (`docs/BENCHMARKS.md`).
- BBH covers 1 of 27 subtasks. IFEval covers a documented subset of check types (coverage 0.6).
  HumanEval has 10 problems (an earlier probe had 5). LongBench truncates context to fit 4096
  tokens.
- The dev laptop is thermally throttled: throughput drifts 20-30% across a session. A/B runs
  are interleaved, medians reported.
- No benchmark number is a final claim. ARC-AGI and LongBench three-run spreads are
  pending; the other repeated benchmarks are deterministic (spread 0.00).
- The 2 GiB reserve policy was infeasible at 512 MiB; D11 sets 64 MiB from measurement.

## The 2 GiB envelope

- Measured: generator alone (peak 1712 MiB) and four organs pooled (peak 1451 MiB), both PASS
  under 2048 MiB.

> 2026-12-22 note: later runs measured six, seven and eight organs (peak 1967 MiB, 81 MiB
> headroom). The lines above describe the M9 state only; see `docs/BENCHMARKS.md`.
- Not measured: the full organ set. Embedding, JEPA, VAD and reranker organs lack local GGUF
  runners in the pool. The budget table is enforced in code (`xenarch-core::budget`,
  `residency`), but a full-set measurement is open.

## Architecture

- KV branching exists as an exact block-store/state-adapter layer (`kv.rs`, `xenarch-kv`), not as
  a serving loop inside a real attention kernel.
- The Mind Image compartments are path-namespaced keys in a flat map; the chamber taxonomy is
  enforced by construction, not by a nested container type.
- The Mind Image checksum and ledger chain use BLAKE3 (format 2; format 1 images are read
  and upgraded on load). The journal and KV spill still use FNV-1a torn-write detection. The
  image is not signed: a writer can rewrite it and recompute the chain, so it is not
  tamper-proof across trust boundaries.
- Routing is first-applicable-method by arity; no learned routing.
- No weight training in this run. Learning is memory and methods only.
- One user, one machine, Linux only. No other OS has been tested.
- Multi-tenant isolation is out of scope; the sandbox boundary exists but is not a security
  proof.

## Safety

- Autonomy is sandbox-scoped (bubblewrap: no network, read-only root, workspace writes,
  timeouts). External API calls are egress to a user-configured endpoint and must be consented
  per service.
