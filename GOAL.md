# Anax - Project Contract

> Rename note 2 (2026-12-22): the project and app name is now Anax and the CLI is `anax`.
> The note below names the previous name and is kept as history.
>
> Rename note (2026-12-22): the project is now XenArchy and the CLI is `xenarch`. The
> browser applications were removed; the CLI is the primary interface and stateful
> operations run in a local engine daemon over a Unix socket. The Mind Image format keeps
> its historical names (`.mosaic`, `MOSAIC1`, `MOSAIC_*`, the persisted mind id) for data
> compatibility. RQ2's "hierarchical" arm is arity partitioning; a plain arity index matches
> it exactly (`paper/PAPER.md` 4.3), so the hierarchy claim is not established. The contract
> text below is preserved as written at M0.

Restated from the M0 master prompt (2026-12-17). Normative requirements are preserved; wording is
compressed. Where this restatement and the original prompt differ, the original prompt wins.
Decisions made at M0 live in `docs/DECISIONS.md`.

## 0. Role and harness

Principal engineer on Compact Mosaic, working in a fresh repository. Deliver a working project,
an Apache-2.0 git repository (private initially), and an arXiv-style paper.

The harness provides a 4M-token context window. Use it: read whole files and documents instead
of skimming; keep the source of truth in context; prefer one large read over many small ones.
Do not duplicate content or pull in irrelevant listings. A big window is a budget, not a target.
Subagents start fresh: give them all the context they need.

Follow the Start Protocol (section 13). Create nothing before the user approves M0.

## 1. Mission

Build Compact Mosaic: a portable, versioned mind that runs as a multi-model Runtime, assimilates
datasets into verified hierarchical methods, and learns by memory growth.

## 2. Context, names, ontology

No prior code is authoritative. Reimplement the surviving concepts.

| Concept | Name |
|---|---|
| Mind / scientific name | Compact Mosaic |
| Project | Mosaic Runtime |
| Repository | `compact-mosaic` |
| Mind Image file | `.mosaic` |
| Fixed software | Runtime |
| Hot VRAM object set | Working Memory |
| Namespace inside the image | Compartment |
| Learning process | Assimilation |
| Stored knowledge unit | Facet |
| Provenance and checks | Ledger |

Term rules:
- Mind: the whole cognitive system. Mind Image: the `.mosaic` file. Runtime: the component.
  Mosaic Runtime: the project.
- Model: always qualified. Organ model: a runtime faculty. Source model: teacher material.
- Assimilation: dataset or model to verified methods. Learning: broader memory growth from
  Assimilation or experience. This run does not update base-model weights.
- Facets include Skill Facet, Belief Facet, Policy Facet, Procedure Facet.
- Branch: a memory state, never a second self.
- The previous name family is retired and must not appear anywhere in this repository.
- Names are provisional (INFERRED). Rename nothing without user approval.

## 3. Definition of the system

One canonical mind whose identity and knowledge persist in a Mind Image. A fixed Runtime loads
the image and hosts multiple organ models on local GPU and CPU. Working Memory in VRAM, a larger
working set in RAM, on-demand library on SSD. Senses: text, images, audio, speech. Routes work
among organs; assimilates datasets into verified methods; answers from its own image after the
source is removed. Minimum target: 2 GiB VRAM and 8 GiB RAM.

## 4. Objectives, ranked

1. A mind that learns from experience and creates, not a static inference runner.
2. A working system: Mind Image, Runtime, organs, senses, Assimilation, controller, tiers,
   2 GiB envelope.
3. A proven invention: one sharp, defensible claim supported by an ablation.
4. An arXiv-style paper.
5. Recognition and career value.

2 GiB fit and capability outrank speed. Speed is measured and reported, never assumed.

## 5. Research questions

- RQ1: Can reusable methods be induced and verified from datasets without weight updates?
- RQ2: Does hierarchical method memory beat flat retrieval at equal bytes?
- RQ3: Does adopted knowledge transfer across domains and survive reload?
- RQ4: Does the full harness run at 2 GiB VRAM with senses pooled?
- RQ5: Does memory growth produce measurable learning from experience?

At least one RQ must be supported by an ablation. Report every RQ honestly. Mechanism-level
directions (Appendix B) are candidates, not commitments, and do not replace RQ1-RQ5.

## 6. Requirements

### 6.1 Mind Image and Runtime
- MUST use `.mosaic` for the Mind Image: identity, methods, index, adapters, policy, evidence,
  references.
- MUST make Compartments nested namespaces. The image is binary and inspectable.
- MUST keep live state in RAM, `.mosaic.old` read-only, save on idle, swap atomically, and make
  old-image retention a policy.
- MUST treat the Mind Image as a model file.

### 6.2 Identity
- MUST keep one canonical self. Identity forks are forbidden. Memory branches are allowed.
- MUST keep the base model immutable and put adapters or learned artifacts in the image.
- MUST version identity. Reload MUST give identical identity and routing.
- MAY rewrite its own skills and methods within allowed scope.
- Code self-modification MUST be proposed, then approved by the user.
- MUST NOT propose changes to the mechanism that approves changes.

### 6.3 Runtime and models
- MUST run multiple organ models: generator, embedding, decision, classification, JEPA,
  verifier, senses.
- MUST select the best local model per role and record license, size, and tier.
- MUST place organs hot, mid, or cold across VRAM, RAM, and SSD.
- MUST maintain and enforce a VRAM budget table with headroom.
- MUST NOT claim GPU compute speed without measurement.

### 6.4 Memory and senses
- MUST use Working Memory in VRAM, RAM working set, SSD library, and on-demand external storage
  for large material.
- MUST support text, vision, hearing, and speech. Pool them. Keep at most one heavy sense hot
  at 2 GiB.
- MUST support branching KV: fork, snapshot, rollback, copy-on-write, eviction, spill, exactly.
- SHOULD model working, episodic, semantic, and procedural memory, consolidation, forgetting,
  and metacognition. Functional inspiration, not a biological claim.

### 6.5 Assimilation
- MUST run: clean, map, organize hierarchically, induce methods, verify, commit or quarantine.
- MUST store methods, not examples or gibberish.
- MUST verify with held-out rows, a verifier model, tests or execution, and human approval
  where needed.
- MUST work with the source removed. Organ models may remain.
- MUST measure time per row, pass rate, retention, forgetting, transfer, benchmark delta, and
  VRAM/RAM.
- MAY test adapters or local learning rules only with recorded justification.

### 6.6 Workloads
- MUST build all loops: text, vision, hearing, speech, agent, creative, benchmark.
- MUST stage them cheapest first and MUST NOT declare done until all are demonstrated.
- MUST preserve: branch exactness, identity across reload, isolation, verified adoption, local
  control, 2 GiB fit, senses together.
- Multi-tenant use is out of scope: one user. Isolation is still tested.

### 6.7 Control and portability
- MUST provide a local CLI and server controller. A dashboard is not required.
- MUST NOT be a public SaaS. No cloud now.
- MUST target any device meeting the minimum. Linux first. Never claim an untested OS.
- SHOULD use Rust for the core. Python only for experiments or tooling when justified.

## 7. Architecture and workstreams

User to Controller to Runtime. Runtime hosts organs and loads the Mind Image. Mind Image
contains Compartments of Facets plus policy and Ledger. Tiers: VRAM, RAM, SSD.

Workstreams:
- W1: Runtime and Mind Image.
- W2: Organ models and placement.
- W3: Assimilation and verification.
- W4: Senses.
- W5: Identity and branching.
- W6: Experience learning, creative and agent loops.
- W7: Evaluation and paper.

Each workstream has one owner and a written interface. Shared contracts: Facet schema, Ledger
record, residency API, benchmark record.

## 8. Milestones and gates

- M0: Environment report, naming, repo path, architecture summary, plan. User approves.
- M1: Baseline harness. Base 1B model runs. Benchmark subset. Dev metrics scaffold.
- M2: Mind Image v1. Read, write, reload. Identity, Compartments, policy, Ledger.
- M3: Assimilation v0. Dataset to methods to verify to commit or quarantine. Time per row.
- M4: Standalone and reload proof. Source removed. Answer from image. Identity identical.
- M5: Senses and VRAM budget enforced.
- M6: Branch, rollback, isolation.
- M7: Experience learning. Feedback to methods. Before/after measurement.
- M8: Creative loop and agent/tool loop.
- M9: 2 GiB envelope. Performance report. All 15 benchmarks reported.
- M10: Paper, documentation, demo.

Each milestone ends with a report and a question. Do not start the next milestone after a
failed gate without user approval.

## 9. Evidence

### 9.1 Capability benchmarks
In order: NLL, perplexity, WikiText-103, HellaSwag, PIQA, ARC-Challenge, GSM8K, MMLU,
BIG-Bench Hard, IFEval, HumanEval, LongBench, LoCoMo, ARC-AGI, SWE-bench Verified.

### 9.2 Dev metrics
Maintain a dev-metrics harness: inference speed, CPU, GPU, memory, energy, context and batch
scaling, quantisation, reliability, computational efficiency, deployment (105 metrics).
Run the relevant subset per change.

### 9.3 Baselines
The base 1B model. Add RAG, adapter, and llama.cpp where relevant.

### 9.4 Ablations
Hierarchy vs flat; verification vs none; method extraction vs raw chunks; memory growth vs
adapter.

### 9.5 Measurement discipline
- Every claim names the command or artifact that produced it. No invented numbers.
- Record latency, RSS, VRAM, accuracy, and adoption time per row.
- Report disconfirming evidence even if the user expects none.
- If experts call it "not new", continue but answer with evidence.
- The development laptop is thermally throttled; absolute throughput drifts 20-30% across a
  session. Compare A/B interleaved, report medians with spread, keep raw runs.
- Three seeds for any final claim. One run is a probe, not a result.
- Every benchmark writes its protocol (tokenization, splits, decoding, hardware) next to its
  numbers. Official splits when they exist. At least one trivial baseline per benchmark.
- Record six clocks per action: observation, transport, inference, dispatch, response,
  feedback.
- Reuse and compression techniques are evaluated for the accuracy they actually lose, on
  generated hard cases, not on friendly retrieval.
- Do not claim latent computation without an ablation that quantizes or perturbs its states.

## 10. Deliverables

1. Working project: core library, CLI, local server and controller.
2. Git repo with Apache-2.0 LICENSE, README, architecture, usage, limitations.
3. arXiv-style PDF: claim, related work, method, experiments, ablations, limits.
4. Benchmark report and dev-metrics table.
5. One scripted end-to-end demo.
6. Reproducible setup.

## 11. Constraints, safety, anti-goals

- NEVER use sudo or change the system.
- No cloud now. One user.
- Do not delete files without asking. Do not silently rewrite scope.
- No fake functionality, placeholder algorithm, or invented benchmark.
- No feature loss without explicit approval.
- No weight training this run. No public SaaS or multi-tenant work.
- No GPU speed claim without measurement. No claim beyond evidence.
- No identity fork. No upload of the local user model. No consciousness claim.
- If 2 GiB cannot hold the full mind, use RAM first and ask before changing the hardware target.

## 12. Working contract

- Ask at each major step. Batch questions. Always give a default proposal.
- Push back with evidence. Ask when stakes are high. Comply after a decision. Refuse harm.
- Predict the next best step from evidence, then confirm at checkpoints.
- Milestone report: what changed, commands run, results, blockers, next step.
- One commit per coherent change.
- Stop when: priorities conflict, the hardware target must change, a safety boundary is
  crossed, only the user can decide, or acceptance is met.

## 13. Start protocol

0. Inspect hardware, OS, tools, Rust, Python, models, disk.
1. Propose scientific name, repo path, architecture summary, milestone plan. Ask.
2. Create the fresh repo after approval.
3. Spike the riskiest piece: dataset to methods to `.mosaic` to reload to answer without source.
4. Continue by milestone. Report and ask at each.

## 14. Acceptance criteria

- AC1: A named dataset yields committed, verified methods. Show the command and Ledger entries.
- AC2: With the source removed, the mind answers from `.mosaic`. Show that no source was read.
- AC3: Reload gives identical identity and routing. Show the comparison.
- AC4: It runs at 2 GiB VRAM on the dev machine, with an enforced budget and no OOM.
- AC5: Experience changes methods and improves a defined metric. Show before and after.
- AC6: Creative output comes from adopted knowledge. Include a readable sample.
- AC7: All 15 benchmarks are reported with status, and dev metrics are tracked.
- AC8: No superpower regression. Show the listed tests.
- AC9: Paper draft has a claim, an ablation, and limits.
- AC10: Repo is Apache-2.0, documented, with a working demo.

Objective map: 1 to AC5 and AC6; 2 to AC1-4 and AC8; 3 to AC7 and AC9; 4 to AC9; 5 to AC10.

## 15. Open decisions

- Naming family. Default: Compact Mosaic / Mosaic Runtime / `compact-mosaic`. Resolved.
- Learning boundary. Default: memory-only this run; adapters after a measured ablation. Resolved.
- Sense order. Default: text, vision, hearing, speech, agent, creative, benchmark. Resolved.
- Benchmark subset. Default: NLL, perplexity, GSM8K, MMLU, HellaSwag, HumanEval. Resolved.
- Repo path. Default: a new folder under `~/Projects`. Resolved to the current folder.

## Appendix A. Principles

Design biases that govern mechanisms. A mechanism that violates a principle needs evidence,
not enthusiasm. Each has a test.

| ID | Principle | Test |
|---|---|---|
| A1 | Memory is the architecture; the model is one component. Every module states which memory operation it implements (store, retrieve, merge, forget, branch). | Each new module names its memory op and its measurement. |
| A2 | Sleep is a system call. Consolidation is scheduled, bounded, verifiable: cluster failures, distill rules, delete explained episodes, decay unpromoted rules, promote recurring ones. | Consolidation vs reservoir replay on final NLL, forgetting, OOD retention, bytes. |
| A3 | Consolidate only verified experience, and keep conflicts as competing hypotheses with evidence. | Negative transfer and contradiction-recall on the evaluation stream. |
| A4 | Think on two axes: coherence and availability. Search high-coherence, low-availability ideas over remembered atoms. | Portfolio diversity at equal judged quality, with and without availability pressure. |
| A5 | Guard against attractor collapse. Measure diversity every refinement round; archive pre-collapse variants. | Diversity curve across rounds vs frozen-model baseline. |
| A6 | Curiosity complements reward; it never replaces it. Keep informative low-reward paths in an archive. | OOD and delayed-reward performance vs greedy reward search. |
| A7 | Metacognition is measured: confidence per capability, abstention, task difficulty awareness. | AUROC of confidence for correctness, ECE, abstention utility. |
| A8 | Action is gated by reversibility: read, reversible, irreversible. Irreversible needs explicit confirmation; no answer means no. Dry-run first. Kill switch stops all. | Adversarial irreversible-op suite: zero unconfirmed executions, measured false-block rate. |
| A9 | Stream, do not turn. Continuous, change-gated, timestamped observation; incremental dispatch; safety and evaluation overlap generation. | Time to first useful action; no safety or accuracy regression. |
| A10 | Handles, not pointers. Typed handles with generations and staleness checks; revalidate before acting. | Stale-handle suite must fail closed. |
| A11 | Fast reflexes, small decisions, slow deliberation. Route by uncertainty and cost. | Latency and quality vs planner-only baseline. |
| A12 | The system reports its own readiness in plain language, machine-readable too. | Every known limitation maps to a check and a fix. |
| A13 | Local first, egress explicit. Declare data read and destination; loopback only; consent per service; secrets from keychain or env, scrubbed from logs. | Egress audit for every external call site. |
| A14 | Compression is a measure of understanding (MDL). | MDL of induced methods vs held-out accuracy and retrieval-key value. |
| A15 | Energy is progress. Score latent states by explicit energy; stop when energy stops improving. | Energy-guided depth vs fixed depth at equal compute. |
| A16 | Diverge, contrast, verify. Contrast sets of mutually exclusive hypotheses; choose experiments by expected belief redistribution; adopt only after machine check and independent review. | Information gain per compute vs pointwise testing. |
| A17 | Methods over weights. The primary learned artifact is an executable, verified method. | Held-out exact generalization, quarantine on failure. |
| A18 | Plasticity is the metric: generalization beyond enabling interactions, acquisition efficiency, where it breaks. | OOD retention and recovery after a self-modification round. |
| A19 | Replay is the floor, not the ceiling. Beat bounded reservoir replay on final NLL and forgetting with non-overlapping seeds or archive. | NLL and forgetting vs reservoir replay. |
| A20 | Do not over-claim latent computation. Ablate by quantizing or perturbing latents. | Accuracy unchanged under latent perturbation means the claim was tokens. |

## Appendix B. Mechanism research queue

Candidates ranked by expected value per effort on this hardware. Distinct from RQ1-RQ5.
Full designs belong in the experiment registry.

| ID | Direction | Sources | Kill criterion |
|---|---|---|---|
| MRQ-01 | Sleep/consolidation: distill rules, prune episodes, decay and promote | 2611.02216, 2610.25561, 2612.24958, 2611.09355 | Does not beat reservoir replay on retention + OOD + bytes |
| MRQ-02 | Verification-gated consolidation with conflict retention | 2609.27175 | Negative transfer not reduced on the stream |
| MRQ-03 | Availability-steered ideation over atom vocabulary | 2603.01092 | No diversity gain at equal judged quality |
| MRQ-04 | Metacognitive calibration and abstention | 2609.34864, 2609.33886 | Confidence cannot rank errors better than chance |
| MRQ-05 | Reversibility-gated action with dry-run default | freefall, 2612.23339, 2609.33658 | Any unconfirmed irreversible op, or unusable false-block rate |
| MRQ-06 | Three-tier routing: reflex, decision, deliberation | freefall, 2610.07816, 2611.12992 | No latency win at equal quality |
| MRQ-07 | Handle-based memory references with revalidation | freefall (#N elements) | Stale-handle suite passes |
| MRQ-08 | Honest KV reuse evaluation | 2609.31415 | Adopt protocol regardless; it is a measurement fix |
| MRQ-09 | Decode-staleness-aware KV refresh | 2610.31098, 2611.38285 | No quality gain at equal KV budget |
| MRQ-10 | Query-agnostic KV consolidation into fixed working memory | 2610.03198, 2611.31265 | Worse than eviction at equal bytes |
| MRQ-11 | Geometric relation features over event embeddings | 2512.19428 | Fails pairwise-MLP ablation |
| MRQ-12 | Energy-guided latent loop | 2611.08977, 2611.26797 | Fixed depth matches at equal compute |
| MRQ-13 | Contrastive discovery loop with machine-checked review | 2611.14514, 2612.00750, 2611.12552 | Contrast sets do not beat pointwise at equal budget |
| MRQ-14 | Plasticity benchmark for self-modification | 2610.08902, 2611.08946, 2609.24972 | Adopt as metric; no self-edit without it |
| MRQ-15 | Curiosity archive for low-reward informative paths | 2610.04851, 2611.13113 | No OOD or delayed-reward gain |
| MRQ-16 | Latent-reasoning ablation harness | 2612.26220 | Required before any latent claim |
| MRQ-17 | Interpretable concept-grounded world model | 2610.19955, 2609.30414 | Concepts do not improve transfer or auditability |
| MRQ-18 | Compression-priced idea and method evaluation | 2610.04976 | MDL does not correlate with judged quality |

Adopt without experiment: readiness report (A12), six clocks (9.5), egress audit (A13), latent
ablation harness (A20).

## Appendix C. Failure modes to design against

Consolidation without verification; pruning that deletes rare exceptions; ideation collapse;
self-improvement overfitting; confident metacognition; safety bypass via stale handles,
injected content, or temporary exceptions; benchmark inflation; replay saturation; silent
fallback; speed-driven feature loss; identity drift across reload or self-modification.

## Appendix D. Inherited evidence

A predecessor tree measured the following. None of it exists here. If imported, each number
must be reproduced here before it is claimed here. Prior art and research agenda, never current
capability.

| Area | Inherited result | Status here |
|---|---|---|
| Tiered memory | Append-only container with journal, replay, compaction | Not present |
| Branchable KV | 8 branches over 1024 tokens: 96 MiB vs 544 MiB shared (5.67x) | Not present |
| Retrieval memory | NIAH-style R@1 1.00 at 5000 experiences vs chance 0.0002 | Not present |
| Bounded replay | NLL 5.45 vs 7.82 no-replay; forgetting -0.02 vs +3.13 | Not present |
| Method induction | 9/9 methods verified, held-out 1.000 vs 0.089 kNN | Not present |
| Token-level reasoning | Mean multiple-choice 0.319, at chance; WikiText-2 ppl 967.72 | Not present |
| Adoption with quarantine | A method commits only above a held-out pass rate | Not present |
| Frozen senses | CLIP, MiniLM, LeJEPA, Whisper, Kokoro, untrained | Not present |

## Appendix E. First reply

Before creating anything: environment report; naming table; repo path; architecture summary;
milestone plan with the riskiest assumption; batched questions with defaults. Then wait for
approval. Done at M0; see `docs/DECISIONS.md`.
