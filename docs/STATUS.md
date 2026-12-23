# Status

Date: 2026-12-22. Repository: private GitHub (Anax). Numbers live in
`docs/BENCHMARKS.md`; this page is the claim log: what is proven, probed, closed or open.

**The whole goal is not claimed as met.** Anax is a research prototype.

## Build and test

`cargo test --workspace` (2026-12-22): **334 tests pass** - 60 CLI, 150 core, 97 env,
1 KV unit, 4 KV integration against the real GGUF (the KV tests skip without the model).
`cargo clippy --workspace --all-targets`: clean. With the CLI's optional `kv` feature:
**77 CLI tests pass** (the KV-daemon integration included).

## Acceptance criteria

| AC | Criterion | State | Evidence |
|---|---|---|---|
| AC1 | Named dataset yields verified methods | Met for numeric and text datasets | `assimilate` / `assimilate-text` plus ledger entries |
| AC2 | Answer with source removed | Met at demo scale | Recorded demo: `ask` 12, source removed, `ask` 15 |
| AC3 | Reload gives identical identity and routing | Met at fingerprint level | `image verify` PASS with a routing fingerprint |
| AC4 | Runs at 2 GiB VRAM, budget enforced, no OOM | Partially met: eight-organ pool measured at 1967/2048 MiB; admission checks the device's free memory and measured organ peaks; it does not own every external allocation | `docs/BENCHMARKS.md`, `docs/LIMITATIONS.md` |
| AC5 | Experience changes methods and improves a metric | Mechanism met, evidence unit-level | `experience` CLI and unit test 0.00 -> 1.00; no benchmark-scale artifact |
| AC6 | Creative output from adopted knowledge | Partial | Drawing organ from stored methods; the vision check is weak |
| AC7 | All 15 benchmarks reported with status | Met as a reporting criterion: all 15 reported; HumanEval is the whole set, MMLU/ARC are 500-item head subsets. No capability claim | `docs/BENCHMARKS.md` |
| AC8 | No superpower regression | Met: the suite above | - |
| AC9 | Paper has claim, ablation, limits | Met at draft level | `paper/PAPER.md`, `PAPER.pdf` |
| AC10 | Apache-2.0, documented, working demo | Met | LICENSE, NOTICE, docs, `scripts/demo_e2e.sh` |

## What is proven (with artifacts)

- Mind Image: bounded binary container with BLAKE3 checksum and ledger, optional Ed25519
  signature, atomic save, journal recovery, branches under one identity. Formats 1 and 2
  still load.
- Numeric and text assimilation with held-out verification, commit/quarantine, and
  answering after source removal.
- Deterministic routing with a reload fingerprint.
- KV sequence-state restore is bit-exact on the real model; the optional `kv` feature lets
  the daemon host a context and account for its allocations.
- CLI-native control: engine daemon over a Unix socket, TUI, shell, completions, installer,
  agent with the permission gate.
- Eight-organ pool under 2 GiB VRAM (1967 MiB), all processes exit 0.
- Arity partitioning reduces evaluations 2.53-4.53x at equal bytes; an explicit arity index
  matches it exactly, so the gain is the partition, not hierarchy.

## Probes (never final claims)

Capability numbers for the frozen 1.46B organ (MMLU 0.526 at n=500, HumanEval 0.396 at 164,
HellaSwag 0.50, PIQA 0.475, ARC 0.725, GSM8K 0.65, BBH 0.55 on one subtask, IFEval 0.167
strict, LoCoMo F1 0.0, ARC-AGI 0.0, LongBench F1 0.0049), timing ratios, the spatial
results, and the equal-bytes studies. One machine, small samples, deterministic repeats.

## Closed as negatives

- Hierarchy as a distinct effect (the index matches it).
- Method memory: four schemes never beat the exact table.
- DoorKey learners: Q, linear Q, REINFORCE, options and R-max at zero successes; curiosity
  4/2000.
- Four spatial descriptor designs: no consistent gain.
- A* and bounded-mechanics planners: no episode changed.
- SWE-bench model patch: 0/1 resolved (the gold harness is 1/1).

## Open

- External reproduction on a second machine.
- Full organ-set VRAM ownership.
- A publishable equal-bytes result beyond in-language families.
- The paper from draft to final.
- Multi-seed coverage for capability benchmarks.

## Recent changes

- 2026-12-23: the consilience learned head was removed after it lost to the pooled statistic;
  `anax consilience` reports support - clash. Equal-bytes accounting switched to serialized artifacts and a seeded text split
  (text 0.447 vs 0.000; the conclusion is unchanged); unified branch operations (one name spans the Mind Image overlay and the KV
  sequence); text chunk baseline added; consilience readout failed its signal test (AUROC 0.047 vs 1.000 for support
  - clash and independent-source count on 16 labeled claims); no weights were fitted. The
  descriptor ablation was rerun after the geometry fix; consilience scorer and a
  script-free SVG method with a structural verifier; SIGPIPE handled without killing child writes.
- 2026-12-22: project renamed Anax; web applications removed; CLI-native runtime with
  Unix-socket daemon, TUI, installer and completions; editable shell; streaming agent;
  Mind Image format 3 (BLAKE3 + optional Ed25519, legacy formats read); daemon KV context
  behind an optional feature; official-scale HumanEval and MMLU; multi-seed and
  out-of-language equal-bytes studies; crash-injection campaign; fresh-clone runbook.
