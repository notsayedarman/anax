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
| 4 | HellaSwag | measured probe | 0.50 (40 items, 0-shot, random 0.25) | `uv run --with datasets python scripts/eval_mcq.py --benchmark hellaswag --n 40 ...` -> `reports/eval-hellaswag-20261217-154128` |
| 5 | PIQA | not run | - | harness ready: `scripts/eval_mcq.py` needs a piqa loader |
| 6 | ARC-Challenge | not run | - | harness ready: needs an arc loader |
| 7 | GSM8K | measured probe | 0.65 (13/20, 0-shot, 256 new tokens) | `scripts/eval_mcq.py --benchmark gsm8k --n 20 ...` -> `reports/eval-gsm8k-20261217-180954` |
| 8 | MMLU | measured probe | 0.40 (40 items, 0-shot, random 0.25) | `scripts/eval_mcq.py --benchmark mmlu --n 40 ...` -> `reports/eval-mmlu-20261217-154752` |
| 9 | BIG-Bench Hard | not run | - | needs task loaders and scoring |
| 10 | IFEval | not run | - | needs instruction-verification harness |
| 11 | HumanEval | blocked | - | needs the code-execution sandbox; not claimed (A8) |
| 12 | LongBench | not run | - | needs long-context harness |
| 13 | LoCoMo | not run | - | needs conversation-memory harness |
| 14 | ARC-AGI | not run | - | needs grid-task harness |
| 15 | SWE-bench Verified | not run | - | needs repo-level agent loop |

Trivial baseline per run: random choice 0.25 for the MCQ probes; GSM8K has no trivial
baseline yet.

## Dev metrics (105-metric harness)

Tracked now: per-item latency (ms), process RSS (via `/usr/bin/time -v` when used),
VRAM total/free (`nvidia-smi` through `mosaic-cli budget`), tokens/s (llama-bench),
perplexity, accuracy, time per assimilation row.

Not tracked yet: energy, context and batch scaling curves, quantisation matrix,
reliability, deployment metrics. The `mosaic-core::metrics` six-clock record exists;
the harness that fills it for every action is open.

## Speed

`llama-bench -p 512 -n 128 -r 3`, CPU, 4 threads: pp512 61.81 +/- 9.72 t/s,
tg128 21.32 +/- 0.15 t/s. Raw: `reports/llama-bench-20261217-153612`.
No GPU speed number until the Vulkan run is measured.
