# Limitations

Every item is known and recorded rather than hidden. Status: research prototype,
2026-12-22. `docs/BENCHMARKS.md` has the numbers; `docs/STATUS.md` has the dated claim log.

## Capability

- Method induction covers numeric expressions over `+ - * /` and a small set of text
  transforms. Richer procedures, string programs and multi-step plans are not implemented.
- The generator is a 1.46B local organ (granite-4.0-h-1b Q4). It is English-centric and weak
  on reasoning: MMLU 0.526 at n=500, HellaSwag 0.50, PIQA 0.475, HumanEval 0.396 on the
  full set. It is not a frontier model and these numbers describe the organ, not Anax.
- Senses are small frozen models (SmolVLM-256M, Whisper base, Kokoro-82M, SigLIP2, Silero
  VAD). The vision check of the drawing organ is unreliable at 256M.
- The reranker organ only works through llama-server's `/v1/rerank`.
- The method-memory line is closed: four schemes (byte masks, structural masks, learned
  metric, slot descriptor) did not beat the exact transition table on DoorKey.
- The learner line is closed for now: tabular Q learns Empty-5x5 but solves DoorKey rarely
  (4 successes in 2000 episodes with curiosity), and linear Q, REINFORCE, options and R-max
  had zero successes at their budgets. This laptop cannot train a general agent from these
  signals.
- JEPA runs as a frozen encoder CLI; it is not part of the pooled organ set. No JEPA
  training objective exists in this repository.
- Multilingual support is a selection constraint, not a demonstrated capability.

## Measurement

- Many benchmarks are probes with 5-40 items. HumanEval (164) and MMLU (500) are now
  official-scale; BBH is one subtask, IFEval a check subset, LongBench context-truncated.
- Repeats at temperature 0 are deterministic, so "three runs" does not estimate variance.
- The laptop is thermally throttled; throughput drifts 20-30% across a session. A/B runs
  are interleaved and medians reported.
- No benchmark number is a final claim, and no result has been reproduced on a second
  machine.

## The 2 GiB envelope

- Measured: the generator alone (1712 MiB in the M9 run, 1002 MiB in a 2026-12-22 rerun:
  the difference is unexplained) and pooled organ sets up to eight organs (1967 MiB of
  2048, 81 MiB headroom).
- The 512 MiB reserve was measured infeasible; the policy reserve is 64 MiB
  (`docs/DECISIONS.md` D11).
- The residency table admits declared object sizes. It now also checks the device's
  actually free memory and the measured peaks of organs the daemon runs, but it does not
  own every allocation of external model processes. "2 GiB enforced" is therefore not a
  whole-system memory guarantee.
- The daemon hosts a KV context only with the optional `kv` feature.

## Architecture

- KV branching exists as exact sequence-state operations (`anax-kv`), with the daemon able
  to host a context; it is not a serving loop inside an attention kernel.
- Mind Image compartments are path-namespaced keys in a flat map; the chamber taxonomy is
  enforced by helpers, not by a nested container type.
- The Mind Image is BLAKE3-checked and can be Ed25519-signed, but it is unsigned by
  default, key management is a file on disk, and there is no key rotation. Trust is explicit
  (`--pubkey` or `trusted_pubkey`), not automatic.
- Routing is first-applicable-method by arity. There is no learned router.
- No weight training in this run: learning is memory, methods, tables and small heads only.
- One user, one machine, Linux only. Multi-tenant isolation is out of scope; the sandbox
  boundary is not a security proof.
- Several learner and spatial modules remain prototypes with documented bugs fixed late
  (descriptor geometry, view indexing); affected numbers are retired, not silently kept.

## Safety and privacy

- Autonomy is sandbox-scoped (bwrap for code execution, workspace path checks for tools).
  The agent's shell tool runs real commands and always asks for irreversible actions.
- External API calls are egress to a user-configured endpoint; dataset rows sent there are
  an egress event that needs consent.
- The repository is private. No benchmark data, model weights or reports are published;
  `reports/` is gitignored and fingerprinted by `docs/report-hashes.sha256`.

## What is not a limitation

- Reporting negative results: that is a strength.
- The Mind Image being simple: simplicity with tests is appropriate.
- Using llama.cpp and frozen models: the project never claims to have trained them.
- Not being a "new paradigm": the paper's own novelty section says no ingredient is new.
