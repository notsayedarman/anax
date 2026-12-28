# 14 - MIT Research Supplement plan

## 1. Research maturity classification

| Label | Verdict | Evidence |
|---|---|---|
| Early research hypothesis | Yes for the "memory-centric mind" thesis | `GOAL.md`, open RQs |
| Experimental prototype | Yes, especially the learner/spatial track | 226 tests, MiniGrid sweeps, negative results |
| Independent research project | Yes | 14.3k lines, paper draft, documented protocols |
| Reproducible research contribution | Not yet | Uncommitted tree, gitignored reports, one machine |
| Potentially publishable contribution | The equal-bytes probe could become a workshop paper | 4 arithmetic datasets, one seed, in-language methods |

Do not present it as more mature than "independent research project with an experimental
prototype". The paper is a draft and has not been reviewed.

## 2. Official MIT requirements (verified 2026-12-20)

Verified from official mit.edu pages (see `13_MIT_MAKER_PORTFOLIO.md` section 6 for the full table and URLs):

- Creative portfolios are optional and go through SlideRoom by the application deadline (EA November 1, RA January 4).
- The Research Supplement needs: a questionnaire, an abstract/poster PDF if available (with a citation if published), and a **research mentor recommendation submitted directly through SlideRoom**. Only one per applicant.
- The Maker Portfolio needs: a questionnaire, up to 25 explained media attachments, at most 2 minutes of video, and for code projects **both the codebase and a working demonstration**. Only one per applicant; $10 fee with waiver.
- Required application parts (not optional): the MIT form, transcript/SSR, two teacher recommendations, SAT or ACT, $75 fee/waiver.
- No dedicated applicant AI policy was located on the official admissions pages; the essays page asks applicants to be honest, open and authentic.

Practical implication: without a mentor who can write a Research Supplement letter, the Maker Portfolio is the realistic channel. The Research Supplement becomes viable once the paper has an external advisor or the developer can nominate a teacher who supervised the work.

MIT's stated values (mission alignment, collaboration, initiative, risk-taking, hands-on creativity, curiosity, balance, character) argue for showing the project honestly, including failures, rather than polishing it into a success story.

## 3. Research dossier to submit

The full research dossier is `12_RESEARCH_PAPER_DRAFT.md` plus the evidence files. For the
supplement, submit a sanitized subset:

- Abstract (below).
- A 2-4 page description: problem, method at a high level, results with caveats, limitations, future work.
- Optionally the demo video or a link to the sanitized portfolio page.
- Do **not** submit the full source, this dossier, `.mosaic` images, or raw reports.

### Submission-ready abstract (sanitized)

> Can a small local AI system learn reusable skills without changing its base model's
> weights? Compact Mosaic is a Rust research runtime built around a versioned,
> checksummed memory image: it induces small executable methods from examples, verifies
> them on withheld data, and stores only those that pass, with an append-only provenance
> ledger. The language model remains a frozen organ. I demonstrated that a method learned
> from a dataset still answers queries after the dataset is deleted, that reloading the
> image reproduces the same identity and routing, and that transformer KV state can be
> branched and restored bit-exactly. On a 2 GiB laptop GPU I measured an eight-organ pool at
> 1967 MiB. I also report negative results: an arity-indexed lookup matched the claimed
> hierarchical speedup exactly, and several memory-based RL schemes failed to beat an exact
> table. The project is an experimental prototype with a draft paper, not a validated new
> learning algorithm, and I state each claim's evidence level.

## 4. What makes this research credible to a reader

- It is reproducible in principle: commands, protocols and raw artifacts exist.
- It reports failures: a full negative-results register.
- It has a working demo with source removal.
- It distinguishes what is proven, measured, probed and hypothesized.
- It is broad: storage, synthesis, systems, RL environments, resource management.

## 5. What will not survive scrutiny (fix or omit)

- Any implication of a "new paradigm" or "new kind of mind".
- The hierarchy claim (already conceded in the paper).
- Any benchmark table presented as a capability of the invention rather than the base model.
- The "2 GiB" claim without the partial-measurement caveat.
- The learner line.

## 6. Plan and timeline

| Week | Action | Output |
|---|---|---|
| 0 | Commit the tree, pin toolchains, fix descriptor bugs | tagged reproducible baseline |
| 1 | Extended equal-bytes study (out-of-language families, seeds) | the one defensible empirical result |
| 2 | Record the 2-minute demo; finalize the abstract; sanitize the portfolio page | submission package |
| 3 | External mock review; resolve authorship statement | final research description |
| 4 | Submit through MIT's system (application-cycle deadline) | done |

## 7. Authorship and honesty statement (to be completed by the developer)

MIT has no dedicated applicant AI policy that this audit could locate on the official
admissions pages; its essays page asks applicants to be honest, open and authentic, and
general integrity expectations still apply. The repository shows heavy agentic AI
assistance. A defensible statement
must name what the developer personally did - research direction, requirements, decisions,
validation, review - and what was AI-assisted, with concrete examples. Do not claim sole
authorship of code you did not write. The portfolio app already has "To confirm" placeholders
for exactly this reason (`apps/portfolio/src/content/contribution.ts`).

## 8. References

Use the verified bibliography in `07_LITERATURE_REVIEW.md`. For the supplement, cite
DreamCoder, PagedAttention, MemGPT, Larimar and Active Neural SLAM as the closest work, and
state plainly that the project combines and measures established mechanisms.

## 9. Contingency

If the equal-bytes experiment fails out of language, the supplement should present the work
as a **negative-results and systems-engineering study** - still a legitimate research
narrative: "I built X, measured it fairly, and found that my own hypothesis failed because Y."
That is often more credible to a research reader than an inflated positive.
