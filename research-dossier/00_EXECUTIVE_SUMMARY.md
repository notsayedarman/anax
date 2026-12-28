# 00 - Executive summary

Audit date: 2026-12-20. Subject: the repository at `/home/raze/Projects/Compact Mossaic`
(branch `audit-fixes-20261218`, HEAD `e35475d` plus 19 uncommitted files and untracked source
and apps).
This dossier is internal; the sanitized external version is `15_EXTERNAL_DISCLOSURE.md`.

## What the project actually is

A local, single-user AI runtime in Rust (four zero-dependency crates, 14,305 lines of
Rust/C++) whose central artifact is a versioned, checksummed binary image of typed knowledge
records plus a hash-chained ledger. It induces small executable methods from examples,
verifies them on held-out rows, commits or quarantines them, and answers from the image after
the source data is deleted. Around this it adds journaled durability, memory branches,
KV-state branching over llama.cpp, an explicit VRAM residency/budget model, pooled senses, a
reversibility-gated tool loop, and a MiniGrid interface with an allocentric spatial memory.
It is not a new neural architecture, not a trained model, and not a validated cognitive
architecture.

## What is genuinely different

Nothing at the mechanism level. Every ingredient has close prior art: DreamCoder for
MDL-driven synthesis, FlashFill/PROSE for text synthesis, PagedAttention/SGLang for KV
branching, MemGPT/Larimar for memory control, Active Neural SLAM for allocentric mapping,
truth-maintenance systems for the epistemic ledger. The defensible novelty is the
**combination, the engineering, and the measurement discipline** - and the project's own
paper says this.

One candidate for a stronger claim is not implemented: a single branch identity spanning
symbolic memory, provenance and KV state. Until it is built and compared with existing
baselines, its novelty is undetermined.

## Strongest evidence

1. **Source-removal answering** - reproduced first-hand: `3,9 -> 12` and `item-42 -> 42!`
   after the datasets were renamed away. Solid at the scale demonstrated (30 and 12 rows).
2. **KV branching exactness** - reproduced first-hand with the real model: restored state
   reproduces next-token logits bit-for-bit, and forks diverge independently.
3. **2 GiB pooling** - the eight-organ pool peaked at 1967 MiB of 2048 MiB with all
   processes exiting cleanly (81 MiB headroom). The generator alone peaks at 1712 MiB.
4. **Equal-bytes method vs raw memory** - 72-byte method at held-out 1.000 vs the best raw
   arm at 0.006-0.024 on four arithmetic families. The most research-shaped result, but a
   single probe with a method language designed for the data.

## Strongest negative results

- "Hierarchy" reduces evaluations only because it is arity filtering; a prebuilt arity index
  matches it exactly (6000 vs 6000). The paper now says so.
- Four method-memory schemes could not beat an exact transition table; tabular/linear Q,
  REINFORCE, options and R-max all failed on DoorKey. The learner line is closed.
- Four allocentric descriptors gave no consistent prediction gain over view descriptors.
- The 512 MiB VRAM reserve was measured infeasible; the policy was reduced to 64 MiB.

## Novelty verdict

Category 3 at best ("new combination of established mechanisms"). No contribution reaches
"potentially new mechanism" on present evidence. Must differentiate from DreamCoder,
PagedAttention, SGLang, MemGPT, Larimar and Active Neural SLAM.

## Research maturity

| Label | Verdict |
|---|---|
| Early research hypothesis | Yes for the "mind" thesis |
| Experimental prototype | Yes, especially the learner/spatial track |
| Independent research project | Yes: documented, tested, reproducible with effort |
| Reproducible research contribution | Not yet: uncommitted code, gitignored reports, single machine |
| Potentially publishable contribution | The equal-bytes probe could become a workshop paper after independent families and seeds |

## MIT portfolio readiness

The artifact is credible material for an optional Maker Portfolio or Research Supplement
because it is real: working code, a demo, a paper draft, measurements and honest negatives.
It is not a reason for admission by itself, and no admission outcome is predictable. The
critical gaps are a recorded demonstration, a resolved authorship statement, a clean
reproducible release, and a one-claim narrative the developer can defend live. Details:
`13_MIT_MAKER_PORTFOLIO.md`, `14_MIT_RESEARCH_SUPPLEMENT_PLAN.md`.

## Confidentiality

The full source, this dossier, the raw reports and the `.mosaic` images should stay private.
MIT submission does not create confidentiality. Send only the sanitized summary, a demo
video and public-safe numbers; decide about patent interest before any public preprint.

## Top five actions

1. Commit the working tree, pin toolchains and publish a hashed report subset.
2. Fix the `region_descriptor` centring bug and the `slot_descriptor` index order; rerun the affected ablations.
3. Run the extended equal-bytes experiment across out-of-language families with seeds; pre-register the kill criterion.
4. Record the two-minute demo, including source deletion.
5. Write the one-claim abstract and practice defending it at three levels; keep the "mind" vocabulary out of external material.

## Candid evaluation

This is an unusually broad and honest three-day build by an agentic system under human
direction. Its scientific value now lies in the measurement of its own claims, including the
ones that failed. It is not yet a novel contribution to computer science; it could become a
small, credible one if the equal-bytes question is pursued seriously and the negative
results are treated as results rather than setbacks. The biggest risk is not technical - it
is narrative inflation: presenting a well-engineered assembly as a new kind of mind. The
repository's own documents mostly resist that temptation; external material must too.
