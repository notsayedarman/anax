# Benchmark report

Every row names the command or artifact that produced it. Numbers are probes unless a row
says otherwise; no row is a final claim. Protocol files sit next to the raw runs in
`reports/` (gitignored) and are fingerprinted by `docs/report-hashes.sha256`.

## Machine and model

Omarchy Linux, Intel i7-8550U (4c/8t), 15.5 GiB RAM, NVIDIA MX150 2048 MiB.
Generator: granite-4.0-h-1b Q4_K_M, 856 MiB, 1.46B parameters (llama-bench).

## Measurement discipline (what a number must survive)

Harness fixes are applied to every arm, never to one benchmark, and the old and new
numbers are reported side by side:

- 2026-12-23: HumanEval extraction strips the spinner, banner and prose and keeps the last
  fenced block; multiple-choice decoding is grammar-constrained (GBNF). Both re-runs are
  recorded next to the old numbers: no accuracy change beyond noise on MMLU/ARC, a
  within-noise change on HumanEval with fewer syntax failures.
- 2026-12-23: `eval_mcq.py --permute` evaluates every rotation of the choices and maps
  predictions back, reporting the original-order and the permutation-averaged accuracy
  side by side. ARC choices are rendered A-D (normalized) rather than with the dataset's
  own labels, so permuted and unpermuted runs use one format.

Not done, by principle:

- no prompt tuning against the test items and reporting the best;
- no training on benchmark data or its near-duplicates;
- no dropping failed seeds or keeping only the best run;
- no subset-only reporting (IFEval reports coverage for this reason);
- no calling a 3-instance SWE-bench sample a benchmark score;
- self-consistency or pass@k is reported with `k`, never silently.

## The 15 contract benchmarks (generator organ - not Anax's mechanism)

| # | Benchmark | Status | Result | Artifact |
|---|---|---|---|---|
| 1 | NLL | measured (derived) | 2.583 per token = ln(PPL 13.2300) | derived from #2 |
| 2 | Perplexity | measured probe | 13.2300 +/- 0.56720 | `reports/ppl-wikitext103-*` |
| 3 | WikiText-103 | measured probe | same run: test split, 20 of ~500 chunks, ctx 512 | same |
| 4 | HellaSwag | probe, 3 runs | 0.50 (40 items, chance 0.25); runs identical | `reports/eval-hellaswag-*` |
| 5 | PIQA | probe, 3 runs | 0.475 (19/40, chance 0.5 for two choices; an early note said 0.25) | `reports/eval-piqa-*` |
| 6 | ARC-Challenge | probe, then 500-item head subset | local granite-4.0-h-1b: **0.725 (29/40) probe; 0.68 at n=500** twice - with and without grammar-constrained decoding, identical (340/500, chance 0.25; 0.6925 excluding 9 malformed numeric answer keys). **NIM override `nemotron-3.5-lightning-30b-a3b`: 0.95 (19/20 at n=20) via `reports/eval-arc-20261228-124725`.** | `reports/eval-arc-20261223-151411`, `reports/eval-arc-20261223-182205`, `reports/eval-arc-20261228-124725` |
| 7 | GSM8K | probe, 3 runs | 0.65 (13/20) | `reports/eval-gsm8k-*` |
| 8 | MMLU | probe, then 500-item head subset | **0.526 (263/500)** twice - with and without grammar-constrained decoding; the n=40 probe was 0.40. Predictions skew to "C" | `reports/eval-mmlu-20261222-162534`, `reports/eval-mmlu-20261223-185737` |
| 9 | BIG-Bench Hard | probe, 1 of 27 subtasks | 0.55 (22/40, `boolean_expressions`, chance 0.5) | `reports/eval-bbh-*` |
| 10 | IFEval | probe, check subset | strict 0.167 on 12 supported prompts, coverage 0.6 | `reports/eval-ifeval-*` |
| 11 | HumanEval | probe, then the whole official set | **0.3963 (65/164)** on the full set, bwrap-sandboxed, baseline 0.0; a re-run with noise-stripped extraction gave **0.3659 (60/164)** - CIs overlap, so no measurable gain (syntax failures 65 -> 56, wrong answers 32 -> 42). Earlier: 0.60 at n=10, 0.80 at n=5 | `reports/eval-humaneval-20261222-115301`, `reports/eval-humaneval-20261223-175406` |
| 12 | LongBench | probe, 3 runs | mean F1 0.004878 (10 items, triviaqa, context truncated to 12000 chars), runs identical | `reports/eval-longbench-triviaqa-*` |
| 13 | LoCoMo | probe, 3 runs | F1 0.0, EM 0.0, evidence recall@10 0.425 (20 items, categories 1-4) | `reports/eval-locomo-*` |
| 14 | ARC-AGI | probe, 3 runs | exact 0.0 (0/20), output shape 14/20, echo baseline 0.0 | `reports/eval-arc-agi-*` |
| 15 | SWE-bench Verified | harness validated; model patch evaluated | gold 1/1 resolved, then 3/3 on a second sample (`gold.anax-gold3.json`); the model patch is a single instance: 0/1 resolved, 0 errors | `reports/gold.mosaic-*.json`, `reports/compact-mosaic__granite-*.json` |

All repeated rows are deterministic at temperature 0 (spread 0.00). They are repeats, not
seeds: they do not estimate run-to-run variance.

> 2026-12-23 option-permutation study (100 items, all four rotations):
> - MMLU: **0.42 in the original order, 0.35 averaged** (per order 0.42 / 0.34 / 0.31 / 0.33).
> - ARC-Challenge: **0.65 in the original order, 0.69 averaged** (per order 0.65 / 0.66 / 0.68 / 0.76).
>
> The order effect is about 11 points in both, but the single recorded order was the
> luckiest for MMLU and the unluckiest for ARC: a one-order number can be wrong in either
> direction. Averaged numbers are the honest estimate.
>
> The two HumanEval runs overlap in CI and were not paired-tested; the extraction changed
> between them, so neither is a clean delta. HumanEval and MMLU are now at official scale; the rest are small probes.

## Supplementary benchmarks

| Benchmark | Result | Artifact |
|---|---|---|
| SVAMP (40 maths word problems, 0-shot) | 0.825 (33/40), 3 runs identical | `reports/eval-svamp-*` |
| Arithmetic battery through the Mind Image (300 queries) | 300/300 exact across ints, negatives, decimals | `mind-nemotron.mosaic`, `ask` |
| 2D spatial memory (MiniGrid, 3 seeds x 30 episodes) | single-room navigation 1.000; multi-room 0.367 / 0.422 / 0.678 (0.422 / 0.422 / 0.722 with the Monte Carlo selector) | `reports/spatial-*`, `docs/SPATIAL-MEMORY.md` |

## Speed and memory

CPU, 4 threads, `llama-bench -p 512 -n 128 -r 3`:

| Run | pp512 (t/s) | tg128 (t/s) |
|---|---|---|
| 2026-12-17 | 61.81 +/- 9.72 | 21.32 +/- 0.15 |
| 2026-12-22 rerun | 66.32 +/- 2.94 | 19.31 +/- 0.42 |

The spread is session drift on a throttled laptop, not a speed claim.

GPU (Vulkan, MX150, `-ngl 99`): prompt 21.7 t/s, generation 10.2 t/s - **slower than CPU**
for this 1B model. Partial offload (`-ngl 20`, ctx 4096): 1285 MiB, 3.7 t/s. GPU residency
here is a memory constraint, not a speed win.

VRAM envelope (`scripts/vram_envelope.sh`, sampling nvidia-smi every 0.2 s):

| Run | Peak | Mean | Samples | Exit |
|---|---|---|---|---|
| 2026-12-17 | 1712 MiB | 1583 MiB | 28 | 0 |
| 2026-12-22 rerun | 1002 MiB | 825 MiB | 37 | 0 |

The difference between the two runs is not yet explained; both are probes with their
protocols beside them.

Pooled organ sets (`scripts/vram_pooled.sh`):

| Set | Peak VRAM | Peak RAM | Exits |
|---|---|---|---|
| 4 organs | 1451 MiB | 9569 MiB | all 0 |
| 6 organs | 1967 MiB | 9342 MiB | all 0 |
| 7 organs | 1968 MiB | - | all 0 |
| 8 organs (3 runs) | 1967 / 1967 / 1967 MiB | ~9.4 GiB | all 0 |

81 MiB headroom at the worst case. Context size barely matters (1024/2048/4096: 1684 /
1694 / 1712 MiB in the original run): the weights dominate. The 512 MiB reserve was
measured infeasible; the default reserve is 64 MiB (`docs/DECISIONS.md` D11). With the
generator and vision both offloaded, the generator failed to start: the one-heavy-sense
rule is real.

KV state: 58.1 MB at a 512-token context. The Rust adapter restores sequence state
bit-exactly (same-context clone, fresh context, file reload) and forks diverge
independently. A 2026-12-22 battery adds 24 checks across 2 contexts x 3 prompts: clone,
restore into a context that never saw the prompt, rollback by sequence removal plus
restore, and a diverging fork.

## Method-memory ablations

Hierarchy versus flat (same method set and bytes, interleaved timing, medians):

| Setting | Flat evals | Arity evals | Ratio | Time ratio |
|---|---|---|---|---|
| 60 methods, 100 queries | 5060 | 2000 | 2.53x | 1.18x |
| 400 methods, 200 queries | 10200 | 4000 | 2.55x | 1.16x |
| 800 methods, 300 queries, 4 arities | 15180 | 6000 | 2.530x | 1.175 / 1.141 / 1.179x |
| 800 methods, arities 2/4/6/8 | - | - | 1.500 / 2.530 / 3.443 / 4.533 | 1.089 / 1.169 / 1.296 / 1.422x |
| Real image, 3 methods, arities 1-3 | 12000 | 6000 | 2.00x | 205 vs 206 ns |

The fair baseline: a prebuilt arity index evaluates **exactly** the hierarchical count
(800 methods, 300 queries: flat 15180, hierarchical 6000, index 6000; three runs), with
timing within noise (index 60/100/59 ns vs hierarchical 57/92/56 ns). The gain belongs to
the arity partition, not to hierarchy.

Equal bytes, method versus raw example memory:

| Study | Result |
|---|---|
| Method vs best raw-chunk prefix on four arithmetic families | method held-out 1.000; best chunk 0.006-0.024 |
| 500 arithmetic datasets x 5 seeds | method mean 0.768 vs chunk 0.268; 282 method wins, 8 chunk wins, 210 ties |
| 120 out-of-language datasets x 5 seeds (modulo, piecewise, noisy) | method 0.000 vs chunk 0.000 in every family |
| 120 out-of-language text datasets x 10 seeds (vowel removal, character sort, duplication, word capitalization, Caesar shift, delimiter extraction) | method 0.000 vs chunk 0.000 in every family |
| 500 text-transform datasets x 5 seeds | method 0.447 vs chunk 0.000; 225 method wins, 0 chunk wins, 275 ties |

The in-language advantage does not transfer out of language, and at this byte budget
neither arm generalizes there.

## Learning and spatial memory

World models on DoorKey (20 train / 10 held-out episodes unless noted):

| Model | Accuracy | Coverage |
|---|---|---|
| Exact transition table | 0.874 | 0.988 |
| k-NN k=1 | 0.841 | 1.000 |
| Hybrid, region descriptor | 0.931 | 0.961 exact |
| Method memory (4 schemes) | 0.832-0.860 | ~0.99 |
| Structural masks, 60 training episodes | 0.763 vs exact 0.849 | - |
| Cross-task transfer 5x5 -> 6x6 | exact 0.824, methods 0.821, NN 0.641 | - |

> 2026-12-23 rerun after the descriptor geometry fix (`anax methods`, DoorKey-5x5,
> 20 train / 10 eval episodes, 1000 eval steps): exact 0.9166 accuracy at 0.911 coverage,
> method memory 0.8613 at 0.786, k-NN k=1 0.847 at 1.000, weighted k-NN 0.847
> (`reports/descriptor-rerun-20261223-114644`). The rows above were measured with the
> mis-centred descriptor and are retired. The conclusion survives: method memory does not
> beat the exact table.

Learners:

| Setting | Result |
|---|---|
| Tabular Q, Empty-5x5, 300 episodes | return 0.024 -> 0.473; 150/300 successes |
| Tabular Q, DoorKey-5x5, 300 episodes | 0 successes |
| Curiosity, DoorKey, 2000 episodes | 4 successes (0.002), no rising trend |
| Linear Q, DoorKey, 300 / 1000 episodes | 0 successes |
| Options learner, DoorKey, 300 episodes | 0 successes |
| R-max, DoorKey, 300 episodes x 3 seeds | 0 successes |
| REINFORCE over the map descriptor | 0 successes |
| Metacognitive controller, 2 tasks | 299/1 selection (starved); 294/6 with staleness |
| Potential shaping, DoorKey, 500 episodes, weight 0.5 / 2.0 | 1 success each |

Spatial map: single-room environments 1.000; multi-room 0.367 / 0.422 / 0.678 (default) and
0.422 / 0.422 / 0.722 (Monte Carlo). Descriptor sweep rerun on 2026-12-23 after the geometry fix
(`reports/spatial-memory-20261223-120950`): map navigation 1.000 on Empty/DoorKey/MultiRoom,
and the memory descriptor beats the object descriptor in 1 of 3 (DoorKey 0.591 vs 0.525,
Empty 0.575 vs 0.625, MultiRoom 0.430 vs 0.478) - no consistent gain, reproduced. All sampled multi-room failures classified as
exploration gaps (90 episodes per environment). Four descriptor designs gave no consistent
gain over the equal-length view descriptor; one had a geometry bug (fixed 2026-12-22) so
those comparisons are retired pending a rerun.

Build profile (feed, 1000 datasets, 29,373 rows): debug 45.4 s vs release 18.4 s
(2.47x), with identical results (1218 batches with a commit, 711 quarantined). The
experiment drivers now prefer the release binary. Inference is unchanged: llama.cpp is
already a release build, and 4 threads remains optimal (6 and 8 threads were slower:
tg128 18.4 and 14.6 t/s versus 19.0).

## NIM override results (external endpoint, not local)

These rows run through `anax setup api` against `http://127.0.0.1:37892/v1`
with `nvidia/nemotron-3.5-lightning-30b-a3b` (thinking generator, returns
`reasoning_content`). They measure the generator organ substrate on a larger
model; they are not Anax memory-mechanism scores.

| Benchmark | Result | Artifact |
|---|---|---|
| ARC-Challenge (n=20) | 0.95 (19/20, chance 0.25) | `reports/eval-arc-20261228-124725` |
| MMLU (n=20) | 0.65 (13/20, chance 0.25) | `reports/eval-mmlu-20261228-125038` |
| Humanity's Last Exam (n=100, raw) | 0.15 (15/100) | `reports/eval-hle-20261228-190236` |
| Humanity's Last Exam (n=100, adjusted excl. judge_review) | 0.19 (15/79) | `reports/eval-hle-20261228-190236` |
| HLE judge_review flagged (uncertain / no MC letter) | 21/100 | `reports/eval-hle-20261228-190236` |

All other benchmark rows on this page are measured on local
granite-4.0-h-1b Q4_K_M unless a row says otherwise. NIM rows are one run,
no seeds, not a final claim.

Energy, batch and context scaling curves beyond the envelope runs, a quantisation matrix,
deployment metrics, latency under load, a second machine, and any external reproduction.
The six-clock record type exists; only the inference clock is filled by `anax measure`.
