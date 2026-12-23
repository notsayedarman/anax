# Problems Addressed

Scope: this page answers, for a research-paper reader, which concrete problems with
LLM-based systems Anax addresses and which it explicitly does not solve. It is grounded
only in repository artifacts: `GOAL.md`, `docs/LIMITATIONS.md`, `docs/STATUS.md`,
`docs/BENCHMARKS.md`, `paper/PAPER.md`, `paper/NEGATIVE-RESULTS.md` and
`paper/EQUAL-BYTES.md`. Every claim names its source, and every number is copied from one
of those documents; this page adds no measurement of its own.

Labels used in the last column:

- **demonstrated**: a working artifact or a recorded demo shows it.
- **measured**: a number comes from a stored artifact.
- **probe**: a small sample, explicitly not a final claim.
- **negative**: it was tested and did not beat its baseline, or it failed.

## Problems addressed

| Problem | What Anax does about it | Evidence (artifact or doc) | How well established |
|---|---|---|---|
| Durable learning without weight updates: a small local system cannot fine-tune per task. | Keeps the learned artifact in a versioned Mind Image of executable methods; the base model stays fixed and learning is memory, methods, tables and small heads only. | `paper/PAPER.md` §1, §3.3; `docs/LIMITATIONS.md` (Architecture); `GOAL.md` §1, §6.2 | demonstrated: numeric and text assimilation with held-out verification (`docs/STATUS.md` AC1) |
| Stored memory does not generalize: raw examples answer only what they stored. | Induces executable methods, verifies them on held-out rows, and compares method memory against raw-example memory at equal bytes, including where it fails. | `paper/EQUAL-BYTES.md` §3; `docs/BENCHMARKS.md` (Equal bytes) | measured, bounded: 0.768 vs 0.268 (numeric) and 0.447 vs 0.000 (text) in language; 0.000 vs 0.000 out of language |
| Unverified knowledge is adopted silently. | Commit or quarantine after held-out verification, a ledger record per decision, and contradictions kept side by side. | `paper/PAPER.md` §3.2-§3.3, §5; `docs/STATUS.md` AC1 | demonstrated (pipeline); the verification-vs-none ablation is unit evidence only |
| Answers depend on the source dataset still being present. | Answers from the Mind Image after the source is removed. | `docs/STATUS.md` AC2; `paper/PAPER.md` §5 | demonstrated at demo scale (path absence, not syscall tracing) |
| Identity and routing drift across reload. | Canonical identity in the image; deterministic first-applicable-arity routing; before/after reload fingerprint. | `docs/STATUS.md` AC3; `paper/PAPER.md` §4.2 | demonstrated at fingerprint level |
| Persistent memory is corrupted by a crash or a torn write. | Atomic save (fsync, backup rotation, single rename), journal recovery, BLAKE3 checksum, optional Ed25519 signature; crash-injection campaign. | `paper/PAPER.md` §3.1, §4.8; `docs/STATUS.md` | measured: every crash point and 50 randomized crash states reopened a valid image |
| KV state cannot be forked, restored or rolled back exactly. | `anax-kv` binds named branches to llama.cpp sequence ids; fork by state copy, rollback by sequence removal plus restore. | `paper/PAPER.md` §4.7; `docs/BENCHMARKS.md` (KV state) | measured: bit-exact, 24 checks over 2 contexts x 3 prompts; 58.1 MB at a 512-token context |
| Several organs and senses do not fit a small GPU. | Residency state machine and VRAM budget, admission against free memory and measured organ peaks; pooled senses with one heavy sense hot. | `docs/BENCHMARKS.md` (Pooled organ sets); `docs/LIMITATIONS.md` (The 2 GiB envelope) | measured, partial: eight-organ pool 1967 of 2048 MiB with 81 MiB headroom; not a whole-system guarantee |
| An agent can take irreversible actions. | Every tool is declared read, reversible or irreversible; irreversible calls need explicit confirmation; a dry run executes nothing. | `paper/PAPER.md` §3.8; `GOAL.md` Appendix A, A8 | demonstrated in code (enforced in code, not by prompt convention) |
| Memory branching must not fork identity. | Memory branches are overlays over an immutable base under one canonical identity; snapshot, rollback and eviction rules are explicit. | `paper/PAPER.md` §3.5; `docs/STATUS.md` (What is proven) | demonstrated |
| Objects leave the view and the agent must remember where they are. | An allocentric map built from egocentric views plus pose; it persists in the image and resumes in a fresh process. | `paper/PAPER.md` §4.5; `docs/BENCHMARKS.md` (2D spatial memory) | probe: single-room navigation 1.000; multi-room 0.367 / 0.422 / 0.678, and 0.422 / 0.422 / 0.722 with Monte Carlo selection |
| Method lookup is a linear scan whose cost grows with the method count. | Partitions methods by the query's arity, which reduces evaluations at equal bytes. | `paper/PAPER.md` §4.3; `docs/BENCHMARKS.md` (Hierarchy versus flat) | measured: 2.53-4.53x fewer evaluations; the hierarchy effect itself is negative (an explicit arity index matches it exactly) |

## Not solved

The record below shows problems Anax does not solve, or claims it does not establish.
Each entry names the document that shows it.

### Capability and tasks

- **General reasoning at frontier level.** The generator is a 1.46B local organ, "not a
  frontier model": MMLU 0.526 at n=500, HellaSwag 0.50, PIQA 0.475, HumanEval 0.3963 at
  164 items (`docs/LIMITATIONS.md`; `docs/BENCHMARKS.md`).
- **Long-context and memory question answering.** LongBench F1 0.0049 with truncated
  context; LoCoMo F1 0.0 (`docs/BENCHMARKS.md`).
- **Abstract reasoning.** ARC-AGI exact 0.0 (0/20) (`docs/BENCHMARKS.md`).
- **Software engineering from a model patch.** SWE-bench Verified: the gold harness is
  1/1, the model patch 0/1 resolved (`docs/BENCHMARKS.md`; `docs/STATUS.md`).
- **Learning an agent from sparse reward.** DoorKey: tabular Q, linear Q, REINFORCE,
  options and R-max at zero successes; curiosity 4 successes in 2000 episodes with no
  rising trend (`paper/NEGATIVE-RESULTS.md` §3.3; `docs/BENCHMARKS.md`).
- **Richer method induction.** Coverage is numeric expressions over `+ - * /` and a small
  set of text transforms; richer procedures, string programs and multi-step plans are not
  implemented (`docs/LIMITATIONS.md`).
- **Multilingual capability.** Multilingual support is a selection constraint, not a
  demonstrated capability (`docs/LIMITATIONS.md`).
- **Vision checking.** The drawing organ's vision check is unreliable at 256M
  (`docs/LIMITATIONS.md`).

### Memory and method claims

- **Hierarchy as a distinct effect.** An explicit arity index matches the hierarchical
  evaluation count exactly, so the gain belongs to the partition (`paper/PAPER.md` §4.3;
  `docs/STATUS.md`, Closed as negatives).
- **Method memory beating an exact transition table.** Four schemes scored 0.832-0.860
  against exact 0.874; a post-fix rerun gives 0.8613 against 0.9166
  (`paper/NEGATIVE-RESULTS.md` §3.2; `docs/BENCHMARKS.md`).
- **Allocentric memory as a predictive representation.** Four descriptor designs gave no
  consistent gain over equal-length view descriptors (`paper/NEGATIVE-RESULTS.md` §3.4).
- **A learned consilience readout.** AUROC 0.047 against 1.000 for `support - clash`; the
  head was removed from the product (`paper/NEGATIVE-RESULTS.md` §3.5; `docs/STATUS.md`).
- **Experience learning at benchmark scale.** The mechanism is met at unit level
  (0.00 -> 1.00) with no benchmark-scale artifact (`docs/STATUS.md` AC5;
  `paper/PAPER.md` §3.4).
- **Memory growth versus an adapter.** The ablation was not run; no adapter is trained in
  this run (`paper/PAPER.md` §5).
- **Equal-bytes advantage outside the method language.** Both arms score 0.000
  (`paper/EQUAL-BYTES.md` §3).
- **JEPA as a trained organ.** It runs as a frozen encoder CLI only; no JEPA training
  objective exists in the repository (`docs/LIMITATIONS.md`).

### Measurement and deployment

- **Whole-system 2 GiB enforcement.** The residency table does not own every allocation
  of external model processes, so "2 GiB enforced" is not a whole-system memory guarantee
  (`docs/LIMITATIONS.md`; `docs/STATUS.md` AC4 partially met).
- **External reproduction and variance estimates.** One machine, no second-machine
  reproduction; deterministic repeats at temperature 0 do not estimate variance
  (`docs/LIMITATIONS.md`; `docs/STATUS.md`, Open).
- **Energy, quantisation matrix, deployment metrics, latency under load.** Not measured
  (`docs/BENCHMARKS.md`, Not measured).
- **Security proof and multi-tenancy.** One user, one machine, Linux only; the sandbox
  boundary is not a security proof and multi-tenant isolation is out of scope
  (`docs/LIMITATIONS.md`).
- **Portable trust.** The image is unsigned by default, the key is a file on disk, and
  there is no key rotation (`docs/LIMITATIONS.md`).
- **A learned router.** Routing is first-applicable-method by arity; there is no learned
  router (`docs/LIMITATIONS.md`).
