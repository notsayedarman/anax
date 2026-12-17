# Milestone log

Each milestone ends with what changed, commands run, results, blockers and the next step.

## M0 - approved 2026-12-17

- Environment: Omarchy Linux, i7-8550U (4c/8t), 15.5 GiB RAM, MX150 2048 MiB, 100 GiB free.
- Naming confirmed; repo path `/home/raze/Projects/Compact Mossaic`; decisions D1-D9.
- Riskiest assumption named: 1B-class generator plus pooled senses under 2 GiB VRAM, and
  dataset to verified methods to answer-without-source.
- Gate: approved by the user ("Gp" read as go, after the survey and organ slate).

## M1 - baseline harness

### Done
- llama.cpp CPU build (b8d32bd), granite-4.0-h-1b Q4_K_M downloaded (901,162,208 bytes,
  Apache-2.0).
- Smoke generation: "The capital of France is Paris." (`--temp 0`, 24 tokens).
- `llama-bench` (856 MiB, 1.46B params, CPU 4 threads): pp512 61.81 ± 9.72 t/s,
  tg128 21.32 ± 0.15 t/s. Raw: `reports/llama-bench-20261217-153612`.
- WikiText-103 test perplexity, 20 chunks, ctx 512: PPL 13.2300 ± 0.56720.
  Raw: `reports/ppl-wikitext103-20261217-153725`. Probe only, not a final claim.
- HellaSwag, 40 items, 0-shot: accuracy 0.50 (random 0.25). Raw:
  `reports/eval-hellaswag-20261217-154128`.
- MMLU, 40 items, 0-shot: accuracy 0.40 (random 0.25). Raw:
  `reports/eval-mmlu-20261217-154752`.
- GSM8K, 20 items, 0-shot, 256 new tokens: accuracy 0.65 (13/20). Raw:
  `reports/eval-gsm8k-20261217-180954`.
- Dev-metrics scaffold: `mosaic-core::metrics` (six clocks), `scripts/bench_llama.sh`
  (protocol next to raw numbers).
- Rust CLI `doctor` readiness report and `budget` admission check; 17 tests passing.

### Open
- HumanEval: harness deferred until the code-execution sandbox exists (A8). Not claimed.

### Notes
- The model is labelled 1B but llama-bench reports 1.46B parameters. Recorded, not hidden.
- The laptop is thermally throttled: pp512 spread ±9.72 t/s in one session.
- One run per benchmark. Probe, not a result. Seeds and repeats at M9.
