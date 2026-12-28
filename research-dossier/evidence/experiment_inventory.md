# Experiment inventory

All experiments recorded in the repository's documents, with their artifacts and this
audit's verification status. "Artifact checked" means the raw directory was opened and the
number matched the document. "Prose only" means the number appears in a milestone/status log
but no raw artifact was found in `reports/`.

## Capability benchmarks (base organ, not the invention)

| Benchmark | n | Result | Artifact | Audit |
|---|---|---|---|---|
| NLL / Perplexity / WikiText-103 | 20 chunks, ctx 512 | 13.2300 +/- 0.5672 (NLL 2.583) | `reports/ppl-wikitext103-20261217-153725` | Artifact checked (protocol + llama output) |
| HellaSwag | 40 | 0.50 (random 0.25), 3 identical runs | `reports/eval-hellaswag-20261218-105823` | Artifact checked (`summary.json`) |
| PIQA | 40 | 0.475 | first `reports/eval-piqa-20261217-190800` | Documented; not opened |
| ARC-Challenge | 40 | 0.725 | first `reports/eval-arc-20261217-184637` | Documented; not opened |
| GSM8K | 20 | 0.65 | `reports/eval-gsm8k-20261218-110149` | Artifact checked |
| MMLU | 40 | 0.40 | `reports/eval-mmlu-20261217-220001` | Artifact checked |
| BIG-Bench Hard | 40, 1 of 27 subtasks | 0.55 | `reports/eval-bbh-20261217-193504` | Documented; not opened |
| IFEval | 12 supported prompts | strict 0.167, coverage 0.6 | `reports/eval-ifeval-20261217-193853` | Documented; not opened |
| HumanEval | 10 | pass@1 0.60 | `reports/eval-humaneval-20261218-112121` | Artifact checked |
| LongBench (triviaqa) | 10, truncated | F1 0.004878 | `reports/eval-longbench-triviaqa-20261218-121136` | Documented; not opened |
| LoCoMo | 20 | F1 0.0, EM 0.0, evidence recall@10 0.425 | `reports/eval-locomo-20261218-113155` | Artifact checked |
| ARC-AGI | 20 | exact 0.0, shape 14/20, echo baseline 0.0 | `reports/eval-arc-agi-20261218-114648` | Artifact checked |
| SWE-bench Verified | 1 instance | gold 1/1 resolved; granite patch 0/1 | `reports/gold.mosaic-20261217-215110.json`, `reports/compact-mosaic__granite-4.0-h-1b.mosaic-20261217-230050.json` | Artifacts present |
| SVAMP | 40 | 0.825 | `reports/eval-svamp-20261218-142529` | Documented; not opened |
| Arithmetic battery | 300 | 300/300 | `mind-nemotron.mosaic` (68 facets of `(add v0 v1)`) | Mechanism checked; number prose only |

## System measurements

| Measurement | Result | Artifact | Audit |
|---|---|---|---|
| llama-bench CPU pp512/tg128 | 61.81 +/- 9.72 / 21.32 +/- 0.15 t/s | `reports/llama-bench-20261217-153612` | Documented |
| Vulkan MX150 prompt/gen | 21.7 / 10.2 t/s | in BENCHMARKS | Prose only |
| VRAM envelope, generator | peak 1712 MiB, mean 1583, 28 samples | `reports/vram-envelope-20261217-190717` | Documented |
| VRAM envelope, ctx 1024/2048/4096 | 1684 / 1694 / 1712 MiB | in BENCHMARKS | Prose only |
| Pooled 4 organs | 1451 MiB, all exits 0 | `reports/vram-pooled-20261217-202201` | Documented |
| Pooled 6 organs | 1967 MiB, 9342 MiB RAM | `reports/vram-pooled-20261218-110951` | Documented |
| Pooled 7 organs | 1968 MiB | `reports/vram-pooled-20261218-114725` | Documented |
| Pooled 8 organs | 1967 MiB (3 runs), 81 MiB headroom | `reports/vram-pooled-20261218-115843` | Artifact checked (protocol) |
| KV state size | 58.1 MB at 512 ctx | in M6 | Prose only |
| KV adapter exactness | bit-exact logits, independent forks | `crates/mosaic-kv/tests/kv_exact.rs` | Executed in this audit against the real model |

## Method-memory ablations

| Experiment | Result | Artifact | Audit |
|---|---|---|---|
| Hierarchy vs flat, 60 methods / 100 queries | 5060 vs 2000 evals (2.53x) | MILESTONES | Prose only |
| Hierarchy vs flat, 400 / 200 | 10200 vs 4000 (2.55x), 3 runs | MILESTONES | Prose only |
| Hierarchy scaling 800 / 300, arities 2/4/6/8 | 1.500 / 2.530 / 3.443 / 4.533 | `reports/ablate-*` | One artifact checked (2.530) |
| Real-image hierarchy (3 methods, arities 1-3) | 12000 vs 6000 (2.00x) | MILESTONES | Prose only; the current `mind.mosaic` has one arity and gives 1.000 |
| Fair index baseline, 800 / 300 | flat 15180, hier 6000, index 6000 | `reports/ablate-fair-20261219-170937` | Artifact checked |
| Method vs chunks | method 1.000 vs chunk 0.006-0.024 | `reports/ablate-chunks-20261219-174413` | Documented |
| Verification threshold ablation | commits at 0.5, quarantines at 0.9 | unit test only | Prose only |
| Experience before/after | 0.00 -> 1.00 | unit test only | Prose only |

## Learning and spatial experiments (summary)

| Track | Key results | Artifact |
|---|---|---|
| Exact world model (DoorKey, held-out) | 0.874 accuracy, 0.988 coverage | MILESTONES |
| kNN k=1 | 0.841 at 1.000 coverage | MILESTONES |
| Hybrid + region descriptor | 0.931 overall, 0.961 exact | MILESTONES |
| Method memory (4 schemes) | 0.832-0.860 vs exact 0.874: no gain | MILESTONES |
| Q-learning Empty-5x5 | return 0.024 -> 0.473, 150/300 | MILESTONES |
| Q-learning DoorKey | 0 successes; curiosity 4/2000; linear/REINFORCE/options 0; R-max 0 | `reports/learner-rmax-20261219-174648` for R-max |
| Controller multi-task | 299/1 starvation; 294/6 with staleness | MILESTONES |
| Spatial single-room | 1.000 success | `reports/spatial-memory-*` |
| Spatial multi-room (default) | 0.367 / 0.422 / 0.678 | `reports/spatial-expand-20261218-225744` and later |
| Spatial multi-room (Monte Carlo) | 0.422 / 0.422 / 0.722 | `reports/spatial-mcts-20261219-112444` (checked: per-seed rows average to these) |
| Spatial descriptor ablation (4 designs) | no consistent gain | `reports/spatial-memory-20261218-230706` and earlier |
| Map image save/reload | identical signature | reproduced in this audit on Empty-5x5 |
| Map resume | same outcome, 2-4 fewer steps | `reports/spatial-resume-20261218-203616` |

## Notes

- Repeated benchmark rows are deterministic at temperature 0; their spread is 0.00 by construction and does not estimate run-to-run variance.
- Reports are gitignored, so none of these artifacts ship with a clone.
- Where only a document records a number, this inventory says "Prose only" even when the number is probably correct.
