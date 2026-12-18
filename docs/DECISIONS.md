# Decisions

One record per resolved decision. Append; do not rewrite history.

## D1 - Repository path (M0)

- Decision: `/home/raze/Projects/Compact Mossaic`, the existing empty folder. User choice.
- Consequence: folder spelling "Mossaic" is kept; the project and git repository are named
  `compact-mosaic`. No rename without user approval.

## D2 - Naming table (M0)

- Confirmed as written in GOAL.md section 2: Compact Mosaic / Mosaic Runtime /
  `compact-mosaic` / `.mosaic` / Runtime / Working Memory / Compartment / Assimilation /
  Facet / Ledger.
- Names remain provisional (INFERRED).

## D3 - User survey (M0)

| Topic | Answer |
|---|---|
| Language coverage | Multilingual |
| License policy | Permissive only: Apache-2.0, MIT, BSD |
| Organ runtime | Rust core + GGUF |
| Priority | 2 GiB fit + speed |
| Main model | External OpenAI-compatible endpoint via user API key (orchestrator); local granite for demo; users may bring their own model |
| Senses | All four: text, vision, hearing, speech |
| Base generator size | Larger is better in principle; granite-1b for the demo, external model via key |
| Workload focus | Research + paper |

Note: the external endpoint is an explicit user override of the "no cloud" default. Egress is
limited to the user-configured endpoint and must be recorded per A13.

## D4 - Organ slate v1 (M0)

| Role | Model | Size | License | Tier |
|---|---|---|---|---|
| Main generator | External OpenAI-compatible endpoint | 0 VRAM | user config | remote |
| Local generator / demo | `ibm-granite/granite-4.0-h-1b` Q4_K_M GGUF | 901 MB | Apache-2.0 | hot in demo |
| Decision / router | `Qwen/Qwen3-0.6B` Q8_0 GGUF | 639 MB | Apache-2.0 | mid |
| Embedding, hot | `TwinSunsLLC/multilingual-e5-small-gguf` | ~120 MB | MIT | hot |
| Embedding, quality | `Qwen/Qwen3-Embedding-0.6B` Q8_0 GGUF | 639 MB | Apache-2.0 | cold |
| Classification | Frozen multilingual embedding + kNN prototypes | 0 extra | n/a | hot |
| Verifier / reranker | `ggml-org/Qwen3-Reranker-0.6B-Q8_0-GGUF` | 639 MB | Apache-2.0 | mid |
| Vision understanding | `ggml-org/SmolVLM-256M-Instruct-GGUF` Q8 + mmproj | 175 + 104 MB | Apache-2.0 | mid |
| Vision sense | SigLIP2-base, GGUF preferred, ONNX fallback | TBD | Apache-2.0 | hot |
| Hearing gate | `handy-computer/silero-vad-v6.2-gguf` | 1.2 MB | MIT | hot |
| Hearing sense | `handy-computer/whisper-small-gguf` | TBD | Apache-2.0 | mid |
| Speech out | `ggml-org/Kokoro-82M-GGUF` | ~86 MB q8 | Apache-2.0 | hot |
| Multilingual TTS | Piper voices GGUF | 10-32 MB per voice | per voice, verified upstream | cold |
| ASR challenger | `handy-computer/Qwen3-ASR-0.6B-gguf` Q4_K_M | 590 MB | Apache-2.0 | cold |
| Vision JEPA | `jepacpp/lejepa-vits16-pretrain-in1k-GGUF` f16 | 44 MB | Apache-2.0 | hot |
| Video JEPA | `jepacpp/vjepa2_1-vitb-384-GGUF` q8_0 | 119 MB | MIT | mid |
| Audio / speech / text JEPA | `ltuncay/Audio-JEPA-base`, `labhamlet/speech-jepa-base-asr-960h`, `athenista/slm-tavenel-jepa-124m` | 342 / 359 / 496 MB | MIT / BSD-3 / MIT | cold experiment |

Piper caveat: GGUF mirrors carry mixed upstream voice licenses (LocalAI repo untagged, cstr
CC-BY-4.0). Adopt a voice only after its upstream license is verified permissive.

## D5 - Creative organ: draw, do not generate (M0)

No image-generation model. The creative organ emits an executable drawing method (SVG, HTML or
canvas code), the sandbox renders it, and the vision organ checks the result. Methods over
weights (A17).

## D6 - Structured output (M0)

Router and verifier outputs use GBNF grammars. No parse failures by construction.

## D7 - Code verification (M0)

Code methods are verified by execution in a sandbox, not by model opinion.

## D8 - Resolved contract defaults (M0)

- Learning boundary: memory-only this run.
- Benchmark subset: NLL, perplexity, GSM8K, MMLU, HellaSwag, HumanEval.
- Sense order: text, vision, hearing, speech, agent, creative, benchmark.
- Git: local private repository, Apache-2.0, no remote yet.
- `GOAL.md`: saved at repo root as a faithful restatement of the M0 prompt.

## D9 - Inference baseline (M0)

llama.cpp from source is the M1 baseline runner (explicitly allowed by GOAL.md 9.3). The Rust
core is the Runtime; C++ tooling stays outside the core. No CUDA speed claim until measured.

## D10 - Tessera review (M0/M6/M9)

Reviewed `/home/raze/Projects/Tessera` (MIT, the predecessor tree). No prior code is
authoritative: concepts are reimplemented here, and inherited numbers must be reproduced in
this repository before they are claimed (GOAL.md Appendix D).

Adopted, approved by the user:
- KV per-layer blocks, sequence shards, committed length (min across layers), version
  counters, snapshot-aware eviction.
- Vault-style durable layer: append-only journal, replay on open, torn tail ignored,
  compaction by atomic rewrite.
- Mind Image chamber taxonomy plus an epistemic ledger of claims and evidence, and an
  identity-revision policy.
- Explicit residency state machine: host/device/mirrored/in-transfer states; a conflicting
  access is an error, never a silent copy or fallback.
- Adoption threshold comparison (their 0.5 vs our 0.9) on the same data, with a quarantine
  chamber for rejected methods.
- A Rust JEPA encoder, to enable the selected JEPA organ without a new C++ toolchain.
- Benchmark suite/protocol documentation and model-portfolio planning numbers as targets to
  reproduce or refute.

Not adopted: multi-tenant serving (one user), wgpu/CUDA backends (Vulkan is measured),
wholesale code copying (reimplement), sandbox capability model (not selected).

Status: recorded now; implementation is staged across M6 (KV, residency), M2 (chambers,
journal), M3 (thresholds) and M5 (JEPA).

## D11 - VRAM reserve policy (M9)

- Measured: generator alone peaks at 1712 MiB (ctx 4096; 1684 at 1024, 1694 at 2048);
  six-organ pool peaks at 1967 MiB. Headroom under the 2048 MiB target: 81 MiB worst case.
- Decision: default reserve is 64 MiB, not 512 MiB. 512 MiB is infeasible for this
  generator on the MX150 and was never enforced in practice.
- Alternative kept open: reduce `-ngl` below 99 if a larger reserve is ever needed.
- The budget check still refuses any admission that would exceed 2048 MiB.
