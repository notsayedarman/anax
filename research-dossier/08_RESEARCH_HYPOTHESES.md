# 08 - Research hypotheses

The project's claims translated into testable propositions. Each entry gives the proposition
P, independent variable (IV), dependent variable (DV), controls, baselines, data,
metrics, expected observation under P, and the falsification condition. "Evidence now" is
this audit's reading of the current artifacts.

## H1 - Verified method memory answers after the source is removed

- P: A method induced from a dataset and committed to the image answers queries after the
  source file is deleted, without reading it.
- IV: source present vs deleted; method committed vs not.
- DV: answer correctness on held-out queries; syscall trace showing no source open.
- Controls: same query stream, same image; a query whose arity has no method.
- Baselines: no-method image (must fail); source-backed oracle.
- Data: arithmetic and text datasets with a disjoint query set, not only training rows.
- Metrics: exact-match accuracy, fraction of queries, open() calls on the source path.
- Expected under P: accuracy identical before/after deletion; zero source opens.
- Falsification: any read of the source, or a wrong answer after deletion.
- Evidence now: **supported** for two datasets by first-hand reproduction (`ask 3,9 -> 12`,
  `apply-text item-42 -> 42!`); the no-source read is evidenced by path absence, not strace
  (not installed), and queries were drawn from the learned function, not an independent set.

## H2 - Arity partitioning reduces lookup work at equal bytes

- P: Filtering candidate methods by the query's arity evaluates fewer methods than a flat
  scan over the same method set.
- IV: lookup organization (flat / arity filter / explicit arity index).
- DV: deterministic method-evaluation count; median latency.
- Controls: identical method storage and bytes; same query stream; interleaved timing.
- Baselines: flat scan; explicit index (the fair baseline).
- Data: synthetic sets with 2-8 arities and a real image.
- Metrics: evaluations per query, median ns, agreement of answers.
- Expected: ratio <= number of arities; index equals the arity filter exactly.
- Falsification: evaluation ratio <= 1 on the same set.
- Evidence now: **supported for the partition** (2.530 at 800 methods / 4 arities, exact
  index match), **not supported for hierarchy as such**: the explicit index is identical, and
  timing is within noise. The research claim "hierarchical memory is better" is effectively
  refuted in this design; the engineering claim "arity indexing is a cheap win" holds.

## H3 - Induced methods generalize better than raw stored examples at equal bytes

- P: At equal-or-fewer stored bytes, a verified method has higher held-out accuracy than a
  raw-example store with exact match plus nearest neighbour.
- IV: storage arm (method vs raw chunk prefix).
- DV: held-out exact-match accuracy.
- Controls: same train/held split, same byte accounting, same query set.
- Baselines: 1-NN, exact lookup, linear regression, small decision tree.
- Data: several function families (linear, product, affine with constants, piecewise), more
  than the four G2M arithmetic sets, plus text transforms.
- Metrics: accuracy, bytes, and accuracy at fixed bytes.
- Expected under P: method accuracy substantially higher at equal bytes for rules in the
  method language.
- Falsification: chunk arm matches or beats the method at equal bytes on a majority of
  families.
- Evidence now: **probe-positive** (72 B method held-out 1.000 vs best chunk 0.006-0.024 on
  four arithmetic datasets, `reports/ablate-chunks-20261219-*`). Not yet multi-seed, and the
  method language was designed for these data, so the result is close to tautological for
  in-language rules; the interesting test is out-of-language data.

## H4 - Held-out verification prevents wrong commits

- P: Requiring held-out pass >= 0.9 reduces committed-but-wrong methods compared with
  committing on fit alone.
- IV: threshold (none / 0.5 / 0.9).
- DV: wrong-commit rate; downstream answer accuracy on fresh data.
- Controls: same datasets, same induction budget.
- Baselines: fit-only commit; oracle check.
- Data: synthetic noisy rows with known ground truth; real datasets.
- Metrics: precision of committed methods, quarantine rate, false-negative rate.
- Expected: higher precision, some recall loss.
- Falsification: no precision gain at equal recall.
- Evidence now: **unit-level only** (a noisy group commits at 0.5 and quarantines at 0.9).
  No benchmark-scale ablation artifact exists. With 9 held-out rows the 0.9 gate is exact
  fit, so the nominal threshold does less than it appears on small datasets.

## H5 - The image and journal are crash-safe

- P: For any crash point in the save protocol, reopening yields a complete, checksum-valid image
  (old or new), never a torn one.
- IV: injected crash point (before journal append, mid-append, after append, mid-rename).
- DV: decode success, identity version, ledger validity.
- Controls: clean saves.
- Baselines: plain write-in-place (expected to fail).
- Data: generated images; fault-injection harness.
- Metrics: number of crash points yielding an invalid state (must be zero).
- Expected: zero invalid states; at most one lost update.
- Falsification: any torn/invalid image after a crash.
- Evidence now: **partially supported** by unit tests of journal replay and atomic rename
  semantics; no fault-injection campaign exists.

## H6 - KV branching is exact and forks are independent

- P: Restoring a saved sequence state reproduces next-token logits bit-for-bit, and two forks
  from one snapshot diverge independently.
- IV: sequence (original vs restored vs fork).
- DV: full logits vector equality; argmax.
- Controls: same prompt, same context size, deterministic decode.
- Baselines: llama.cpp state API directly.
- Data: several prompts, contexts, and n_seq settings; layered partial sequences.
- Metrics: max absolute logit difference, equality rate.
- Expected: exactly zero difference.
- Falsification: any non-zero difference or cross-fork interference.
- Evidence now: **supported** for one model, one prompt, one context in this audit's run of
  `cargo test --workspace`. Generality across prompts/contexts and rollback is untested.

## H7 - Explicit residency with budget admission prevents OOM

- P: A runtime that admits only within `total - reserve` never OOMs, and refusal leaves state
  unchanged.
- IV: admission policy on/off.
- DV: OOM events, allocation failures, peak VRAM.
- Controls: same workload.
- Baselines: naive placement.
- Data: real organ processes on the MX150.
- Metrics: OOM count (must be 0), utilization, refusal correctness.
- Expected: zero OOM at some throughput cost.
- Falsification: OOM despite admission, or refusal that mutates state.
- Evidence now: **unit-level** (state machine tested; refusal unchanged). The table is not
  wired to real GPU allocations, so the end-to-end property is untested. The one measured
  pool peaked at 1967/2048 MiB.

## H8 - The harness fits 2 GiB VRAM with senses pooled

- P: The generator plus all senses processes stay under 2048 MiB with one heavy sense hot.
- IV: organ set and placement.
- DV: peak sampled VRAM, exits.
- Controls: repeated runs, fixed context, background load.
- Baselines: generator alone.
- Data: eight-organ pool, several contexts.
- Metrics: peak, mean, headroom, exit codes.
- Expected: peak < 2048 MiB in every run.
- Falsification: any run over 2048 MiB or non-zero exit.
- Evidence now: **probe-supported**: 1712 MiB generator, 1967 MiB eight-organ pool (three
  identical runs), 81 MiB headroom. Only one context and one workload; the full set with
  real GPU transfers is not measured.

## H9 - Spatial memory persists and resumes across processes

- P: A map saved as a Belief facet reloads with identical cells, pose, descriptor and path,
  and a fresh process reproduces the episode outcome.
- IV: saved/reloaded vs fresh.
- DV: map equality, success, steps.
- Controls: same seed and environment.
- Baselines: fresh run.
- Metrics: exact map equality, success, SPL-like step ratio.
- Expected: identical map, same outcome, fewer steps.
- Falsification: any map difference or outcome change.
- Evidence now: **probe-supported** at 3 seeds x 10 episodes per env in the project's
  reports; not reproduced in this audit (reports are gitignored).

## H10 - Memory-based descriptors improve prediction or learning over view descriptors

- P: The allocentric map's descriptor beats an equal-length view descriptor as a state key.
- IV: descriptor design (base, ext, all, occupancy) vs view descriptor.
- DV: nearest-neighbour accuracy; learner success.
- Controls: equal descriptor length, same episodes, same learner.
- Baselines: raw view region descriptor.
- Data: seven MiniGrid tasks, 3 seeds x 10 episodes.
- Metrics: NN accuracy, success rate.
- Expected under P: consistent gain across tasks.
- Falsification: no consistent gain.
- Evidence now: **falsified**, the project's own reports find no consistent gain in four
  designs; memory wins 3 of 7 at best. Note: the region-descriptor comparison is itself
  compromised by the centre bug (see `11_TECHNICAL_LIMITATIONS.md`).

## H11 - Monte Carlo belief-space action selection beats the heuristic map policy

- P: Selecting actions by optimistic Monte Carlo rollouts improves multi-room success.
- IV: selector (heuristic vs Monte Carlo).
- DV: success rate per environment.
- Controls: same episodes/seeds/step budget; same map.
- Baselines: default heuristic.
- Data: ObstructedMaze 2Dlhb, 1Q, Full, 3 seeds x 30 episodes.
- Metrics: success, steps.
- Expected: no regression on any env, gain on at least one.
- Falsification: a regression beyond seed bands with no compensating gain.
- Evidence now: **mixed probe**: 0.422/0.422/0.722 vs 0.367/0.422/0.678; a tuning sweep found
  regressions; no per-setting win. The design proposed UCB-MCTS, the code is flat rollout
  averaging.

## H12 - An open-ended learner can compound verified knowledge

- P: A learner with method memory beats exact memory and improves with experience.
- IV: representation/algorithm.
- DV: held-out prediction accuracy; episode success.
- Controls: exact table, NN, equal data.
- Baselines: exact transition table (0.874), NN (0.841).
- Data: DoorKey and family, held-out episodes.
- Metrics: accuracy, coverage, success.
- Expected: method memory > exact.
- Falsification: no gain across schemes.
- Evidence now: **falsified so far**: four method-memory schemes, linear Q, REINFORCE,
  options and R-max all failed to beat exact; the project closed the line. This is the
  project's largest scientific negative.

## H13 - Metacognitive scheduling improves learning progress

- P: Choosing tasks by measured improvement raises total learning progress versus
  round-robin.
- IV: scheduler (improvement-greedy, +staleness, round-robin).
- DV: per-task progress, fairness.
- Controls: identical episodes and seeds.
- Baselines: round-robin (not yet run, per docs).
- Metrics: sum of improvements, min task progress.
- Expected: higher total without starvation.
- Falsification: starvation or no total gain.
- Evidence now: **partial**: starvation observed (299/1), bounded after fix (294/6), but no
  round-robin comparison. The hard task still learns nothing.

## H14 - Experience learning improves a defined metric

- P: Feedback re-induction raises pass rate on held-out feedback.
- IV: feedback applied vs not.
- DV: held-out pass before/after.
- Controls: same initial image.
- Baselines: before.
- Metrics: pass rate.
- Expected: after > before.
- Falsification: no change or worse.
- Evidence now: **unit-test only** (0.00 -> 1.00); no report artifact and no CLI path.

## H15 - Full organ set runs at 2 GiB

- P: All selected organs, pooled, fit under 2048 MiB with the reserve policy.
- Evidence now: **open**: eight organs measured at 1967 MiB; the reranker needed a server path;
  the reserve policy was reduced to 64 MiB because 512 MiB was infeasible.
