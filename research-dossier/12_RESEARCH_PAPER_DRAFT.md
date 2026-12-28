# 12 - Research paper draft (dossier version)

This is an independent draft written from the audit evidence, not an edit of
`paper/PAPER.md`. It chooses the strongest defensible framing rather than the project's
"mind" framing. It is a draft; no number here is a final claim.

## Title

Executable Method Memory: verified symbolic knowledge in a checksummed, branchable image,
compared against raw-example memory at equal bytes

## Abstract

We present an implementation and preliminary evaluation of a memory substrate that stores
verified executable methods - small arithmetic expressions and string-transform pipelines
induced from examples - in a versioned, checksummed binary image with an append-only
provenance ledger. Methods are admitted only after passing a held-out verification gate and
are quarantined otherwise. The image answers queries deterministically after the source
dataset is deleted, survives reload with identical identity and routing, and supports
memory branches under one identity. On a laptop with a 2 GiB GPU budget, the runtime hosts a
1.46B-parameter language model and eight sense/organ processes within 2048 MiB of VRAM
(peak 1967 MiB, 81 MiB headroom), and a Rust adapter over llama.cpp sequence state restores
KV state bit-exactly (verified in this work: full next-token logits equality and independent
fork divergence). In an equal-bytes comparison on four arithmetic families, a 72-byte
induced method reached held-out accuracy 1.000 while the best raw-example arm at the same
byte budget reached 0.006-0.024. We also report a negative: organizing methods by arity
reduces evaluations relative to a flat scan (2.53x at 800 methods, four arities), but a
prebuilt arity index achieves exactly the same count, so the effect belongs to partitioning,
not to hierarchy. All results are probes on one machine; the method language is small and
the evidence for generalization beyond in-language functions is limited.

## Research question

Can a frozen-weight local model system acquire reusable, verifiable knowledge from data and
keep it across restarts and branches, and does an executable symbolic memory outperform
raw-example memory at equal storage cost?

## Background and related work

Enumerative program synthesis with MDL-driven library growth (DreamCoder, arXiv:2006.08381),
example-driven string synthesis (FlashFill, POPL 2011; PROSE, OOPSLA 2015), equivalence-pruned
enumeration (Albarghouthi et al., CAV 2013), and syntax-guided synthesis with verification
(SyGuS, FMCAD 2013) are the intellectual core of the acquisition pipeline. Paged KV memory
with copy-on-write sharing (PagedAttention, arXiv:2309.06180) and prefix-tree reuse (SGLang,
arXiv:2312.07104) are the closest work to the branching KV bookkeeping; llama.cpp provides
the bit-exact sequence state primitive. Agent memory layers (MemGPT, arXiv:2310.08560;
Larimar, arXiv:2403.11901; Voyager, arXiv:2305.16291) share the goal of durable knowledge
without weight updates. Active Neural SLAM (arXiv:2004.05155) is the closest analogue for
the allocentric symbolic map. A full mechanism-by-mechanism comparison is in
`07_LITERATURE_REVIEW.md`.

## Hypotheses

- H1: A committed method answers queries after the source is deleted, without reading it.
- H2: At equal bytes, an induced verified method has higher held-out accuracy than a raw
  example store with exact match plus nearest neighbour.
- H3: Arity-partitioned lookup evaluates fewer methods than a flat scan; an explicit index
  matches it (a prediction the project's own data confirm).
- H4: Held-out admission reduces wrong commits versus fit-only admission.

## Proposed contribution

1. An engineering artifact: a versioned, journaled, branchable image of typed knowledge
   facets with a chained provenance ledger, and a Rust runtime that manages organs under an
   explicit VRAM admission policy.
2. An empirical probe of H2 at equal bytes, including the fair baseline for H3.
3. A documented negative record: method memory does not beat exact transition tables in a
   small RL setting, and memory descriptors do not beat view descriptors for prediction.

We do not claim a new synthesis algorithm, a new neural architecture, or a new learning
principle. Every ingredient has prior art.

## Mathematical formulation

Method induction searches the term algebra over variables and constants with binary
`+ - * /`, ordered by node count `n` (MDL), for

```
e* = argmin_n { e in E_n : pass_fit(e) = 1 and pass_held(e) >= 0.9 }
pass_S(e) = |{ (x,y) in S : |e(x) - y| < 1e-9 }| / |S|
```

with equivalence-class pruning on probe signatures. Routing is the first verified
procedure with `arity(e) = |x|` and `e(x)` defined. The image is
`I = (id, v, policy, F, L)` with ledger
`h_i = FNV1a(h_{i-1} || i || op_i || detail_i)` and a trailing checksum over the body.
KV invariants: `committed_len = min_l layer_len(l)`, blocks evictable only at zero
references, version monotone across append and rollback. Budget:
`used_vram + m <= total - reserve`. Full derivations in `04_MATHEMATICAL_FOUNDATIONS.md`.

## Architecture

Four zero-dependency Rust crates (`mosaic-core` 6.7k lines, `mosaic-env` 3.8k,
`mosaic-cli` 3.4k, `mosaic-kv` 262), a Python MiniGrid bridge and evaluation scripts, and a
local llama.cpp toolchain. The core owns the image, journal, assimilation, routing,
retrieval, branches, KV bookkeeping, residency, senses and the gated tool loop. See
`03_ARCHITECTURE_RECONSTRUCTION.md`.

## Experimental methodology

- Source removal (H1): assimilate, answer, delete the source, answer again; verify the
  image's routing fingerprint. This audit reproduced it for arithmetic (`3,9 -> 12`) and
  text (`item-42 -> 42!`).
- Equal bytes (H2): `mosaic-cli assimilate --chunks` on four G2M arithmetic datasets; the
  chunk arm answers by exact match then L1 nearest neighbour; the best prefix whose byte
  cost does not exceed the method's is reported.
- Lookup (H3): `mosaic-cli ablate`, three arms interleaved, medians over 20 repeats,
  deterministic evaluation counts.
- KV (supporting): `cargo test -p mosaic-kv` against the local granite GGUF.
- VRAM: `scripts/vram_envelope.sh` and `scripts/vram_pooled.sh`, nvidia-smi sampled at
  0.2 s.
- All protocols are written next to the raw runs in `reports/` (gitignored).

## Results available

| Result | Value | Status |
|---|---|---|
| Source-removal answers | 12 and 42! after deletion | reproduced first-hand |
| Method vs chunks, equal bytes | method 1.000 vs best chunk 0.006-0.024 | probe, 4 datasets, `reports/ablate-chunks-20261219-*` |
| Arity filter vs flat | 15180 vs 6000 evals (2.530) | deterministic, three runs |
| Arity index vs arity filter | 6000 vs 6000 evals | deterministic; timing within noise |
| KV restore | full logits equal; forks diverge | verified in this audit |
| 2 GiB envelope | 1712 MiB generator; 1967 MiB eight-organ pool | one workload, sampled |
| Learner | exact table 0.874 > method memory 0.832-0.860 > NN 0.841 | negative |

## Limitations

One machine, one model family, small samples, deterministic repeats that do not estimate
variance, a method language designed around the test families, a held-out gate that is an
exact-fit gate on small splits, a non-cryptographic checksum, and an uncommitted working
tree. The hierarchy result is a negative for the strong claim. The learner line is closed
with negative results. See `11_TECHNICAL_LIMITATIONS.md`.

## References

The verified bibliography is in `07_LITERATURE_REVIEW.md` (DreamCoder, FlashFill, PROSE,
PagedAttention, SGLang, MemGPT, Larimar, Voyager, Active Neural SLAM, Dreamer, Slot
Attention, MiniGrid, and others).

## Future research directions

1. Equal-bytes comparison across out-of-language function families and seeds (the one experiment that could make this publishable).
2. A unified branch identity spanning symbolic facets and KV state, with baselines from prefix-cache servers and experiment trackers.
3. Descriptor-centring fix and a re-run of the spatial/world-model ablations.
4. Official-size capability benchmarks, kept separate from the method-memory claim.
5. A crash-consistency fault-injection campaign for the journal.
6. If a learner is ever restarted: inventory-aware state and BFS-based options, with a pre-registered kill criterion.
