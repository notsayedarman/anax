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
| Main generator | External OpenAI-compatible endpoint (NIM override) | 0 VRAM | user config | remote |
| Thinking generator (NIM) | `nvidia/nemotron-3.5-lightning-30b-a3b` | remote | user config | remote on demand |
| Local generator / demo | `ibm-granite/granite-4.0-h-1b` Q4_K_M GGUF | 901 MB | Apache-2.0 | hot in demo |
| Decision / router | `Qwen/Qwen3-0.6B` Q8_0 GGUF | 639 MB | Apache-2.0 | mid |
| Embedding, hot | `TwinSunsLLC/multilingual-e5-small-gguf` | ~120 MB | MIT | hot |
| Embedding (NIM override) | `nvidia/nemotron-3.5-embed-1b` | remote | user config | remote on demand |
| Classification | Frozen multilingual embedding + kNN prototypes | 0 extra | n/a | hot |
| Verifier / reranker | `ggml-org/Qwen3-Reranker-0.6B-Q8_0-GGUF` | 639 MB | Apache-2.0 | mid |
| Reranker (NIM override) | `nvidia/nemotron-3.5-rerank-1b` | remote | user config | remote on demand |
| Vision understanding | `ggml-org/SmolVLM-256M-Instruct-GGUF` Q8 + mmproj | 175 + 104 MB | Apache-2.0 | mid |
| Vision (NIM override) | `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning` | remote | user config | remote on demand |
| Hearing gate | `handy-computer/silero-vad-v6.2-gguf` | 1.2 MB | MIT | hot |
| Hearing ASR | `handy-computer/whisper-small-gguf` | TBD | Apache-2.0 | mid |
| Hearing ASR (NIM override) | `nvidia/nemotron-asr-streaming` | remote | user config | remote on demand |
| Speech out | `neuphonic/neutts-mini-1` GGUF | 80 MB | NeuTTS Open License 1.1 | hot |
| Speech out (superseded) | `ggml-org/Kokoro-82M-GGUF` | ~86 MB q8 | Apache-2.0 | retired |
| Multilingual TTS | `neuphonic/neutts-nano-*` GGUF | 0.2B | NeuTTS Open License 1.1 | cold |
| Emotional TTS | `neuphonic/neutts-2e-*` GGUF | 0.2B | Apache-2.0 | cold |
| ASR challenger | `handy-computer/Qwen3-ASR-0.6B-gguf` Q4_K_M | 590 MB | Apache-2.0 | cold |
| Vision JEPA | `jepacpp/lejepa-vits16-pretrain-in1k-GGUF` f16 | 44 MB | Apache-2.0 | hot |
| Video JEPA | `jepacpp/vjepa2_1-vitb-384-GGUF` q8_0 | 119 MB | MIT | mid |
| Audio / speech / text JEPA | `ltuncay/Audio-JEPA-base`, `labhamlet/speech-jepa-base-asr-960h`, `athenista/slm-tavenel-jepa-124m` | 342 / 359 / 496 MB | MIT / BSD-3 / MIT | cold experiment |

NeuTTS caveat: Mini 1 is gated on Hugging Face (accept terms, HF token), licensed under
NeuTTS Open License 1.1 (not MIT/Apache), AVX2 required on x86, 30 s cap per call.
Voice encoder is Apache-2.0 (Qwen3-TTS). Commercial use limits apply for organizations
with $1M+ yearly revenue. Kokoro-82M remains on disk but is retired as the default mouth
organ: 47 ms vs 2,752 ms first speech, 0.095 vs 1.081 real-time factor, 206 MB vs 673 MB
peak memory, plus streaming and word timings.

Piper caveat: GGUF mirrors carry mixed upstream voice licenses (LocalAI repo untagged, cstr
CC-BY-4.0). Adopt a voice only after its upstream license is verified permissive.

## D27 - Hybrid organ stack (2026-12-28)

- Local by default: Silero VAD, Whisper, SmolVLM, JEPA, e5-small, Qwen3-Reranker, RuleRouter,
  Deliberation + Judge, Mind Image, NeuTTS Mini 1. Fits under 2 GiB VRAM budget with
  evict-between-steps. No egress, no API key, no network latency.
- NIM override per organ via `anax setup api`: nemotron-3.5-lightning-30b-a3b (thinking
  generator), nemotron-asr-streaming (ASR), nemotron-3-nano-omni-30b-a3b-reasoning (vision),
  nemotron-3.5-embed-1b (embedding), nemotron-3.5-rerank-1b (reranker). Removes local VRAM
  pressure but adds network round-trip and per-token cost. Egress logged per A13.
- Mouth per case: NeuTTS Mini 1 (default, streaming, neutral), NeuTTS-2E (emotion), NeuTTS
  Nano (multilingual), NeuTTS Air (quality).
- Chain: VAD → Whisper → e5 search → RuleRouter → miss → generator → Judge → NeuTTS speaks.
- Generator must be a thinking/reasoning model (returns `reasoning_content`), not raw
  next-token. Judge ladder verifies before mouth speaks.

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

## D12 - Project renamed to XenArchy (2026-12-22)

- Decision: the product is XenArchy; the CLI binary is `xenarch`; the Rust crates are
  `xenarch-core`, `xenarch-cli`, `xenarch-env`, `xenarch-kv`. User request.
- The Mind Image format keeps its historical names: `.mosaic` extension, `MOSAIC1` magic,
  `MOSAIC_*` environment variables and the persisted mind id. Renaming them would orphan
  existing images and configurations, which the migration must not destroy.
- `GOAL.md` keeps its original text with a rename note at the top.

## D13 - The web applications are removed; the CLI is the primary interface (2026-12-22)

- Removed: `apps/gantry` (browser harness), `apps/portfolio` (web portfolio),
  `apps/companion` (Tauri/webview desktop overlay), the loopback progress page and the
  web-only design documents under `docs/superpowers/`.
- Reason: the project becomes CLI-native. The browser surface duplicated runtime access
  that the CLI now exposes, and it kept a second server process, a Node toolchain and a
  webview app alive for no engine capability.
- An archive of the removed trees (source only, no `node_modules`) was written outside the
  repository before deletion.
- Preserved: every engine crate, the runtime API handlers, the MiniGrid bridge, the
  benchmark scripts and the Mind Image format.

## D14 - The engine daemon speaks JSON lines over a Unix socket (2026-12-22)

- The former `mosaic-cli serve` loopback HTTP API is now `xenarch engine run` over a Unix
  domain socket (mode 0600). The CLI is the only client.
- Reason: stateful operations (memory branches, an environment session, VRAM residency)
  need state across CLI invocations; a local socket is the minimal internal layer, and
  filesystem permissions replace web-era Host/Origin checks.
- The SSE event feed is gone. The engine log is the observable stream (`xenarch logs`).
- Direct in-process integration is used wherever no cross-invocation state is needed.
- Consequence: the daemon is Unix-only, consistent with the project's Linux-only contract.

## D15 - Terminal-UI dependencies live in the CLI application crate (2026-12-22)

- `xenarch-cli` now depends on Clap, anyhow, owo-colors, comfy-table, dialoguer, indicatif,
  tracing and tracing-subscriber. `xenarch-core`, `xenarch-env` and `xenarch-kv` keep zero
  external dependencies.
- Reason: the zero-dependency rule is an engine property. A terminal UI is an application
  concern; hand-rolling argument parsing, tables, colours and progress would be worse.
- Not adopted: Tokio (no async I/O in the CLI; the daemon is thread-per-connection and the
  commands are blocking), and Serde for the CLI's own output (the engine's `json::Json`
  is already the single JSON value model; a second representation would duplicate it).

## D16 - The CLI daemon reuses the runtime handlers (2026-12-22)

- The `daemon_*` modules are the former `serve_*` handlers with the HTTP transport removed.
  Their unit tests call the handlers directly and keep passing.
- Reason: preserve every runtime capability (image lifecycle, methods, branches, resource
  admission, environment session, senses) while deleting only the transport.

## D17 - The agent harness and event feed moved into the CLI (2026-12-22)

- `xenarch agent chat|sessions` replaces Gantry's chat agent. It talks to an
  OpenAI-compatible endpoint taken from the config (`agent_base_url`, `agent_model`,
  `agent_api_key_env`), calls engine tools through the daemon and workspace tools through
  the same path sandbox, and persists JSONL sessions under the XDG data dir.
- The permission gate is the engine's: reads run, reversible calls need approval (or
  `--yes`), irreversible calls always ask, and `--dry-run` executes nothing.
- `xenarch events` restores the live event feed over the daemon socket; `xenarch
  experience` exposes the feedback learning loop that had no CLI path.
- Limitation: the agent is non-streaming (one completion per step) in this version.

## D18 - Device memory comes from the device (2026-12-22)

- The VRAM budget's total now defaults to the GPU total reported by the driver
  (`nvidia-smi`) instead of a constant; a missing GPU falls back to the 2048 MiB target.
- `xenarch-kv` exposes `device_memory()` (the linked ggml backends' real free/total bytes,
  via `ggml_backend_dev_memory`) and `BranchingKv`, which binds named memory branches to
  real llama.cpp sequence state: fork by state copy, snapshot, rollback by sequence
  removal plus state restore, eviction by sequence removal, with a monotonic version.
- `resident_bytes()` (model weights + live sequence states + snapshots) is an upper bound;
  the KV integration test admits it against `VramBudget` with the measured device total.
- Still open: the daemon does not host model contexts, so its residency table continues to
  admit caller-declared object sizes. Attributing real allocations end to end remains the
  H7/PF-01 gap.

## D19 - Mind Image format 2 uses BLAKE3 (2026-12-22)

- The Mind Image checksum and ledger chain moved from FNV-1a/u64 to BLAKE3/32-byte hashes.
  This is the first external dependency of an engine crate (`blake3`), justified because
  hand-written cryptography is not acceptable. The zero-dependency convention now has one
  recorded exception.
- Format 2 is written; format 1 is still read, verified with its original FNV chain and
  upgraded in memory, so the next save writes format 2. Both repository images were loaded
  and verified unchanged after the change.
- The journal and KV spill keep FNV-1a: transient torn-write detectors over payloads that
  carry their own integrity.
- The image is not signed. Tamper evidence across trust boundaries still needs a signature
  or MAC.

## D20 - Residency admission checks the device's real free memory (2026-12-22)

- `resource admit` now admits against both the policy budget and the free VRAM the
  driver reports (`nvidia-smi` total minus used), and returns `deviceFreeMib`. Tests and
  constrained deployments can pin the number through `State::device_free_override`.
- Organ processes the daemon runs report measured peaks: `wallMs`, `peakRssKib` and
  `peakVramMib` come from the shared process-tree sampler used by `xenarch measure`.
  A live text sense measured ~1.8 GiB peak RSS and 0 MiB VRAM on the CPU runner.
- Still open: the daemon does not own the KV allocations of external model processes, so
  the residency table tracks what the daemon measures or is told, not every byte on the GPU.

## D21 - Streaming agent output and an editable shell (2026-12-22)

- The agent parses the provider's SSE stream (`data:` chunks) and prints assistant
  deltas as they arrive; tool-call id/name/argument fragments are accumulated across
  chunks into one assistant message. Non-streaming is gone; a reply with no content and
  no tool calls is still a complete (empty) turn.
- `xenarch shell` uses rustyline when stdin is a terminal: line editing and persistent
  history at `<data dir>/shell_history.txt`. Piped input keeps the plain loop, and each
  line still runs as its own `xenarch` process.

## D22 - Signed Mind Images (2026-12-22)

- Format 3 adds an optional Ed25519 signature over a domain-separated message: the
  BLAKE3 digest of the content before the signature field plus the ledger head hash.
  The public key is stored beside the signature; the whole image keeps its BLAKE3 checksum.
- Formats 1 and 2 remain readable (unsigned). Any mutation of a `MindImage` drops its
  signature (`add_facet`, `append_ledger`), and a stored signature that does not match its
  own key and content is rejected on load.
- Keys: `xenarch image keygen` writes `mind.key` (hex seed, mode 0600) and `mind.pub`;
  `xenarch image sign` signs in place. Trust is explicit: `--pubkey`, or the
  `trusted_pubkey` config key. When a trusted key is configured, the daemon refuses to
  open an unsigned or differently signed image.
- `ed25519-dalek` is the second engine dependency (with `blake3`), justified by the same
  rule: no hand-written cryptography. The repository stays single-user and local.

## D23 - Measured organ peaks gate sense admission (2026-12-22)

- Every sense the daemon runs is measured (peak VRAM, peak RSS, wall time). The peak VRAM
  becomes that organ's high-water mark; the next invocation is admitted into the residency
  table against it before the process starts, and refused with numbers if it cannot fit.
  A first run has no mark and is admitted by the device-free check alone.
- `resource show` now reports the real free device memory, the engine's own RSS and the
  per-organ peaks alongside the declared objects. The table is in-memory and resets when
  the daemon stops.
- The interactive shell uses rustyline on a terminal: line editing, persistent history and
  completion generated from the Clap command tree (`complete.rs`). Closed pipes now end the
  process with SIGPIPE instead of a panic.
- `scripts/demo_e2e.sh` records the end-to-end demonstration under
  `reports/demo-e2e-<timestamp>/` (protocol, raw PTY capture, normalized transcript) and
  fails if a required moment is missing.

## D24 - Project and app renamed to Anax (2026-12-22)

- Product: Anax. CLI binary: `anax`. Crates: `anax-core`, `anax-cli`, `anax-env`, `anax-kv`.
- The earlier rename (D12) stays in the record. The `.mosaic` format names, the
  `MOSAIC_*` environment variables and the persisted mind id stay frozen for data
  compatibility.
- The Ed25519 signature domain separator keeps the literal
  `XENARCHY-IMAGE-SIGNATURE-v1`: it is part of the signed message, so changing it would
  invalidate every existing signature. It is a protocol constant, not a product name.
- Configuration reads fall back to the previous `~/.config/xenarchy/config.json` when the
  Anax path does not exist; nothing is ever written there.

## D25 - The daemon can own a KV context (2026-12-22)

- `anax-cli` has an optional `kv` feature that links `anax-kv`; default builds and the
  fresh-clone reproduction stay free of the llama.cpp toolchain.
- With the feature, the engine daemon hosts one KV context: `runtime kv open|fork|decode|
  snapshot|rollback|evict|close|show`. The model and the context allocation are admitted
  into the residency table with the sizes llama.cpp reports, against the policy budget and
  the device's free memory.
- Branches are metadata over that one fixed allocation: llama.cpp allocates the KV cache
  at context load, so per-branch objects would double-count. `resident_bytes` (model,
  context, snapshots) is reported alongside the residency total.
- Verified live: 856 MiB model admitted, a fork decoded to a 55 MiB sequence state,
  snapshot and rollback advanced the branch version, close returned residency to 0 and
  the daemon RSS from ~1.77 GiB to ~51 MiB.

## D26 - Mind Images are `.anax` files (2026-12-22)

- The default extension changed from `.mosaic` to `.anax`. The extension is not part of
  the format: any file loads, so the legacy `.mosaic` images (including the two in the
  repository) keep opening.
- Temporary and backup names follow each image's own extension: `mind.anax` rotates to
  `.anax.old`, a legacy `mind.mosaic` keeps `.mosaic.old`.
- `MOSAIC1` magic, `MOSAIC_*` environment variables and the persisted mind id are
  unchanged: they are format and protocol names, not file names.
- `.gitignore` covers both extensions.
