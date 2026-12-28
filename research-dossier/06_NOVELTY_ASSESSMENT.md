# 06 - Novelty assessment

Source of the prior-art comparison: `07_LITERATURE_REVIEW.md`, produced by a literature
review subagent that ran 50 arXiv title queries and machine-verified every arXiv id it cites.
This file classifies the contributions; it does not repeat the citations.

Scale used:
1. previously established
2. existing mechanism with a new implementation
3. new combination of established mechanisms
4. potentially new mechanism
5. potentially new computational paradigm
6. insufficient evidence to determine novelty

## Contribution-by-contribution

| Contribution as claimed | What the evidence shows | Category |
|---|---|---|
| Binary, checksummed, versioned Mind Image with compartments, policy, ledger | A competent custom container. Closest: Git objects + SQLite/LMDB durability + Datomic history + provenance semirings. No new mechanism. | **2** |
| Journaled crash-safe save/replay | Standard WAL-over-atomic-rename. | **1** |
| Epistemic ledger of claims with two-sided evidence | Truth-maintenance systems (Doyle 1979), AGM belief revision (1985), argumentation frameworks (Dung 1995). Stored as facets with a hash chain; no inference. | **2** |
| Assimilation: enumerative synthesis, MDL ordering, equivalence pruning, held-out gate, quarantine | DreamCoder already combines enumeration + MDL + library growth; FlashFill/PROSE do example-driven string synthesis; Albarghouthi et al. do equivalence pruning; SyGuS does verification-before-acceptance. The assembly into a durable personal memory with commit/quarantine is a packaging difference. | **3** |
| Answering after the source dataset is deleted | Ordinary distillation/non-parametric memorization in effect. The evidence (path absence, first-hand reproduction) is solid engineering, not a new principle. | **2** |
| Arity-partitioned lookup reduces work | Exactly first-argument indexing (Prolog, Rete, term indexing). Measured honestly, and the fair baseline (explicit index) matches it - so the "hierarchy" framing is refuted by the project's own ablation. | **1** |
| Facet-level COW memory branches with one identity | Overlay filesystems, persistent data structures, Git branches. Implementation is new code, concept old. | **2** |
| KV branching with generation handles and bit-exact restore | PagedAttention (COW KV), SGLang RadixAttention (prefix branching), Prompt Cache, and llama.cpp's own sequence-state API. The exactness is an upstream property; the Rust adapter and tests are new engineering. | **3** |
| Residency state machine + VRAM admission | Textbook OS paging (working set) applied to ML organs; FlexGen does tiered placement. | **1** |
| Allocentric spatial memory persisted as a Belief facet, BFS, frontier, Monte Carlo belief planning | Active Neural SLAM maps egocentric to allocentric and plans; the Spatial Semantic Hierarchy, frontier exploration and POMCP are classic; MiniGrid is the standard benchmark. Persisting the map as an inspectable symbolic facet is a small twist. | **3** |
| Frozen JEPA encoders as organs | I-JEPA/V-JEPA + LeCun's position paper. Standard frozen pretrained encoders. | **1** |
| World-model learning in MiniGrid | Dreamer family, MuZero, POMCP. | **1** |
| Continual learning without weight updates | Complementary Learning Systems, DNC, Larimar (episodic memory at inference with rollback), Titans, MemGPT. The symbolic-facet substrate differs; the principle is established. | **2/3** |
| Metacognitive task scheduling by learning progress | Classic curriculum/learning-progress heuristics; options framework. | **1** |
| Unified branch identity spanning symbolic memory and KV state | Not implemented: `branch.rs` and `kv.rs` are separate systems with no integration. Conceptually it would require a cross-layer consistency proof and a baseline comparison. | **6** |

No claimed contribution reaches category 4 or 5 on the current evidence.

## Is there a research-shaped contribution at all?

Three candidates survive scrutiny, in decreasing strength:

1. **Equal-bytes measurement of method memory against raw memory** (H3). If the arithmetic
   result generalizes beyond in-language functions, it is a real empirical statement about
   compression-as-generalization in this setting. Current evidence: one probe on four
   datasets with a method language designed for them.
2. **A unified identity/branch model over symbolic memory, provenance and KV state.** Only
   a systems contribution, and only if implemented as one thing and compared against
   separate baselines (ML experiment tracking; prefix-cache servers). Currently
   insufficient evidence (category 6).
3. **The negative-results record** - method memory never beating exact tables, four
   descriptor designs with no consistent gain, learners failing on DoorKey. Negative
   results are legitimate scientific output, but they do not make the artifact novel.

## What the project must not claim

- A new learning algorithm.
- A new neural architecture or "paradigm".
- Hierarchical memory as a source of speedup (the arity index matches it).
- A working open-ended learner.
- Frontier capability from the 1.46B organ's benchmark probes.
- That 2 GiB fit is achieved with the full organ set (only generator + eight-organ pool was measured).

## Honest one-line verdict

The mechanism inventory is established prior art; the defensible novelty is an
engineering combination with an unusually honest measurement discipline, and its strongest
empirical candidate is the equal-bytes method-vs-chunks comparison, not the "mind" framing.
