# Benchmark report

Every row names the command or artifact that produced it. Probes are one run, no seeds.
Final claims need three seeds (GOAL.md 9.5). Protocol files sit next to the raw runs in
`reports/` (gitignored) and are summarized here.

Hardware: Omarchy Linux, i7-8550U (4c/8t), 15.5 GiB RAM, NVIDIA MX150 2048 MiB.
Model: granite-4.0-h-1b Q4_K_M, 856 MiB, 1.46B params (llama-bench).

## Capability benchmarks (contract order)

| # | Benchmark | Status | Result | Command / artifact |
|---|---|---|---|---|
| 1 | NLL | measured (derived) | 2.583 per token = ln(PPL 13.2300) | derived from the WikiText-103 perplexity run below |
| 2 | Perplexity | measured probe | 13.2300 +/- 0.56720 | `llama-perplexity -m ... -f data/wikitext-103-test.txt -c 512 --chunks 20 -t 4` -> `reports/ppl-wikitext103-20261217-153725` |
| 3 | WikiText-103 | measured probe | same run as #2 (test split, 20 of ~500 chunks) | same artifact |
| 4 | HellaSwag | measured probe, 3 runs | 0.50 (40 items, 0-shot, random 0.25); runs 0.50/0.50/0.50, spread 0.00 | `scripts/eval_mcq.py --benchmark hellaswag --n 40 ...`; first artifact `reports/eval-hellaswag-20261217-154128` |
| 5 | PIQA | measured probe, 3 runs | 0.475 (19/40, 0-shot, random 0.25); runs 0.475/0.475/0.475, spread 0.00 | `scripts/eval_mcq.py --benchmark piqa --n 40 ...`; first artifact `reports/eval-piqa-20261217-190800` |
| 6 | ARC-Challenge | measured probe, 3 runs | 0.725 (29/40, 0-shot, random 0.25); runs 0.725/0.725/0.725, spread 0.00 | `scripts/eval_mcq.py --benchmark arc --n 40 ...`; first artifact `reports/eval-arc-20261217-184637` |
| 7 | GSM8K | measured probe, 3 runs | 0.65 (13/20, 0-shot, 256 new tokens); runs 0.65/0.65/0.65, spread 0.00 | `scripts/eval_mcq.py --benchmark gsm8k --n 20 ...`; first artifact `reports/eval-gsm8k-20261217-180954` |
| 8 | MMLU | measured probe, 3 runs | 0.40 (40 items, 0-shot, random 0.25); runs 0.40/0.40/0.40, spread 0.00 | `scripts/repeat_probe.sh 3 ... eval_mcq.py --benchmark mmlu --n 40`; first artifact `reports/eval-mmlu-20261217-154752` |
| 9 | BIG-Bench Hard | measured probe (one subtask) | 0.55 (22/40, `boolean_expressions`, 0-shot, random 0.25) | `scripts/eval_mcq.py --benchmark bbh --n 40 ...` -> `reports/eval-bbh-20261217-193504`. Only 1 of 27 subtasks; not full BBH. |
| 10 | IFEval | measured probe (check subset) | strict 0.167 on 12 supported prompts (coverage 0.6) | `scripts/eval_ifeval.py --n 20 ...` -> `reports/eval-ifeval-20261217-193853`. Documented check subset; unsupported prompts excluded, not counted. |
| 11 | HumanEval | measured probe, 3 runs | pass@1 0.60 at n=10; runs 0.60/0.60/0.60, spread 0.00. Earlier n=5 probe was 0.80 (small sample) | `scripts/eval_humaneval.py --n 10 ...`; artifacts `reports/eval-humaneval-20261218-111323`, `-111732`, `-112121` |
| 12 | LongBench | measured probe, 3 runs | mean F1 0.004878 (10 items, triviaqa, context truncated to 12000 chars, empty baseline 0.0); runs identical, spread 0.00 | `scripts/eval_longbench.py --n 10 ...`; artifacts `reports/eval-longbench-triviaqa-20261217-205019`, `-20261218-120226`, `-121136`. Truncation is a real limitation |
| 13 | LoCoMo | measured probe, 3 runs | mean F1 0.0, exact match 0.0, evidence recall@10 0.425; runs identical, spread 0.00 (20 items, categories 1-4, empty baseline 0) | `scripts/eval_locomo.py --n 20 ...`; artifacts `reports/eval-locomo-20261217-200304`, `-20261218-112430`, `-112759`. Mirrored data, research use |
| 14 | ARC-AGI | measured probe, 3 runs | exact match 0.0 (0/20); correct output shape 14/20; echo-input baseline 0.0; three runs all 0.0, spread 0.00 | `scripts/eval_arc_agi.py --n 20 ...`; artifacts `reports/eval-arc-agi-20261217-194438`, `-20261218-113526`, `-114648` |
| 15 | SWE-bench Verified | harness validated; model patch evaluated | gold: 1/1 resolved, 0 errors, 13m52s. Model patch (granite, 47-line diff): 0 resolved / 1 unresolved, 0 errors, 1m55s | gold `reports/gold.mosaic-20261217-215110.json`; model `reports/compact-mosaic__granite-4.0-h-1b.mosaic-20261217-230050.json` |

Trivial baseline per run: random choice 0.25 for the MCQ probes; GSM8K has no trivial
baseline yet.

## Supplementary benchmarks (beyond the contract's 15)

| Benchmark | Status | Result | Command / artifact |
|---|---|---|---|
| SVAMP (maths word problems) | measured probe, 3 runs | 0.825 (33/40, 0-shot, 256 new tokens); runs identical, spread 0.00 | `scripts/repeat_probe.sh 3 ... eval_mcq.py --benchmark svamp --n 40`; first artifact `reports/eval-svamp-20261218-142529` |
| Arithmetic battery through the Mind Image | measured | 300/300 exact: small ints, large ints, negatives, decimals (75 each) | `ask` on `mind-nemotron.mosaic`; method `(add v0 v1)` |
| 2D spatial memory (MiniGrid) | measured probe, 3 seeds x 30 episodes | single-room navigation 1.000; multi-room ObstructedMaze 2Dlhb 0.367, 1Q 0.422, Full 0.678; descriptor designs 4, all without consistent gain; learners 3 families, 0 successes | `anax map ...`; artifacts `reports/spatial-expand-20261218-225744` and later; summary `docs/SPATIAL-MEMORY.md` |

## Seeded repeats

- MMLU: three runs, 0.40 / 0.40 / 0.40, spread 0.00 (`scripts/repeat_probe.sh 3`).
- PIQA: 0.475 / 0.475 / 0.475, spread 0.00.
- ARC-Challenge: 0.725 / 0.725 / 0.725, spread 0.00.
- HellaSwag: 0.50 / 0.50 / 0.50, spread 0.00.
- HumanEval (n=10): 0.60 / 0.60 / 0.60, spread 0.00.
- LoCoMo: F1 0.0 / 0.0 / 0.0, evidence recall 0.425 in all three, spread 0.00.
- ARC-AGI: exact 0.0 / 0.0 / 0.0, spread 0.00 (echo baseline 0.0).
- GSM8K: 0.65 / 0.65 / 0.65, spread 0.00.

> 2026-12-22 reruns (fresh artifacts, same documented protocols):
> - Perplexity / NLL / WikiText-103: PPL 13.2300 +/- 0.56720, identical to the original run
>   (`reports/ppl-wikitext103-20261222-114537`). NLL = ln(PPL) = 2.583.
> - llama-bench CPU pp512 / tg128: 66.32 +/- 2.94 / 19.31 +/- 0.42 t/s
>   (`reports/llama-bench-20261222-114959`); the earlier run was 61.81 +/- 9.72 / 21.32 +/- 0.15.
>   Prompt processing is faster, generation slightly slower: session drift on a throttled laptop.
> - VRAM envelope: peak 1002 MiB, mean 825 MiB, 37 samples, runner exit 0
>   (`reports/vram-envelope-20261222-113508`). The earlier 1712 MiB run stands as the recorded
>   M9 measurement; the difference is not yet explained and both are probes.
> - End-to-end demonstration recorded (`reports/demo-e2e-20261222-114502`, protocol next to the
>   transcript): assimilate -> ask 12 -> source removed -> ask 15 -> image verify PASS ->
>   daemon image open and branch fork -> sign -> trusted verify.
> - HumanEval at official scale, full 164-problem set: pass@1 0.3963 (65/164), prompt-echo
>   baseline 0.0, mean 21.4 s/problem, 4 CPU threads, bwrap sandbox
>   (`reports/eval-humaneval-20261222-115301`). The earlier n=10 probe was 0.60; small samples
>   move a lot. This measures the frozen 1.46B organ, not the method-memory contribution.

> 2026-12-22 equal-bytes, out-of-language families (120 datasets x 5 seeds): modulo,
> piecewise and noisy rows. Method held-out 0.000 and best raw chunk 0.000 in every
> family (`reports/equal-bytes-20261222-162150`). At this byte budget neither arm
> generalizes outside the method language: the in-language advantage does not transfer.
> 2026-12-22 equal-bytes, multi-seed (500 arithmetic datasets x 5 seeds): method held-out
> mean 0.768 vs best raw chunk 0.268; method wins 282, chunk wins 8, ties 210
> (`reports/equal-bytes-20261222-160646`). Text-transform datasets are skipped: the chunk
> baseline is numeric-only. Synthetic rows, one machine.

## Dev metrics (105-metric harness)

Tracked now: per-item latency (ms), process RSS (via `/usr/bin/time -v` when used),
VRAM total/free (`nvidia-smi` through `anax budget`), tokens/s (llama-bench),
perplexity, accuracy, time per assimilation row.

Not tracked yet: energy, context and batch scaling curves, quantisation matrix,
reliability, deployment metrics. The `anax-core::metrics` six-clock record exists;
the harness that fills it for every action is open.

## Speed

`llama-bench -p 512 -n 128 -r 3`, CPU, 4 threads: pp512 61.81 +/- 9.72 t/s,
tg128 21.32 +/- 0.15 t/s. Raw: `reports/llama-bench-20261217-153612`.

Vulkan GPU (MX150, `-ngl 99`, one short run during the envelope measurement):
prompt 21.7 t/s, generation 10.2 t/s. Slower than CPU for this 1B model on this
Pascal card. Reported as measured, not as a win.

Partial offload (`-ngl 20`, ctx 4096): peak VRAM 1285 MiB, generation 3.7 t/s.
Less VRAM but much slower: GPU residency here is a memory constraint, not a speed win.

## 2 GiB VRAM envelope

`scripts/vram_envelope.sh`: granite Q4_K_M on Vulkan1 (MX150), `-ngl 99`, n=64,
sampling `nvidia-smi memory.used` every 0.2 s.

- peak 1712 MiB, mean 1583 MiB, 28 samples, exit 0. PASS under 2048 MiB.
- Raw: `reports/vram-envelope-20261217-190717`.
- Caveats: default context, short run, one sample. Larger context and the full
  organ set need re-measurement at M9.

Pooled organs (`scripts/vram_pooled.sh`, `reports/vram-pooled-20261217-202201`):
generator and SmolVLM vision hot on the MX150, Whisper hearing and Kokoro speech in RAM
at the same time.

- peak VRAM 1451 MiB, peak system RAM used 9569 MiB, 219 samples, exits 0/0/0/0.
  PASS under 2048 MiB VRAM.

Six-organ pool (`reports/vram-pooled-20261218-110951`): generator hot on the MX150, and
vision, hearing, speech, JEPA and e5-small embedding all in RAM at the same time.

- peak VRAM 1967 MiB, peak system RAM 9342 MiB, 71 samples, exits 0/0/0/0/0/0.
  PASS under 2048 MiB, but only 81 MiB headroom: the 512 MiB reserve policy is not met in
  practice. Either the reserve policy or the generator placement must change.
- Contention finding: with the generator *and* vision both offloaded to the MX150, the
  generator failed to start (exit 1, peak 1898 MiB). The one-heavy-thing-hot pooling rule is
  real, not theoretical.

- Eight-organ pool: generator on GPU; vision, hearing, speech, JEPA, embedding, Silero VAD
  and the Qwen3-Reranker-0.6B served by llama-server in RAM. The rerank endpoint returns
  0.998 for a relevant document and 0.00001 for an irrelevant one (llama-embedding's rank
  pooling was degenerate). Three runs: peak VRAM 1967 / 1967 / 1967 MiB (spread 0.00), all
  processes exit 0, PASS with ~81 MiB headroom. Peak RAM on the idle machine: 9463 and 9352
  MiB (an earlier run read 10269 MiB as an upper bound while a repeat chain ran).
  Artifacts `reports/vram-pooled-20261218-115843` and the two later runs.
- Reserve policy check (`scripts/vram_envelope.sh` with ctx 1024/2048/4096): peak VRAM
  1684 / 1694 / 1712 MiB. Context size barely matters; the weights dominate. A 512 MiB
  reserve (1536 MiB usable) is infeasible for this generator on the GPU. Measured headroom
  is ~336 MiB at 4096 for a short run, 81 MiB in the six-organ pool. Resolved in
  docs/DECISIONS.md D11: default reserve is 64 MiB.

