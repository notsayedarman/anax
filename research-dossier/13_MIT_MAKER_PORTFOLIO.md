# 13 - MIT Maker Portfolio preparation

Status of MIT policy: see the verified requirements table in section 6. Anything not marked
as verified there is a recommendation, not university policy.

## 1. Problem statement

Local AI systems on small hardware cannot afford to retrain for every new capability, and
retrieval alone returns text rather than checked procedures. Can a system keep durable,
verified, executable knowledge in a single inspectable artifact, use it without the original
data, and still fit in about 2 GiB of VRAM?

## 2. Motivation

- Weight updates are costly, opaque and do not fit the envelope.
- Context is temporary; a file of raw chunks is not verified knowledge.
- A memory-centric design makes the learned artifact inspectable, versioned and portable.

## 3. Technical architecture (disclosable level)

A Rust runtime with four crates and no external Rust dependencies:

1. **Persistence**: a versioned, checksummed binary image holding identity, typed knowledge records, an append-only provenance ledger, atomic saves and a crash-replay journal.
2. **Knowledge**: induction of small executable methods from examples, held-out verification, commit or quarantine, deterministic routing.
3. **Resource**: explicit placement of models across VRAM/RAM/SSD with a budget check, pooled senses, KV state branching over llama.cpp.
4. **Control**: a CLI/controller, a reversibility-gated tool loop, and a MiniGrid environment interface with an allocentric map.

## 4. Main computational mechanisms (what can be said publicly)

- Verified induction with a held-out gate and quarantine (standard synthesis+validation idea, custom assembly).
- Checksummed, versioned image with a hash-chained ledger and journaled saves.
- Copy-on-write memory branches and per-layer KV bookkeeping with bit-exact restore over llama.cpp.
- Explicit residency state machine and VRAM admission.
- Allocentric spatial memory persisted inside the image.

## 5. Implementation details that are safe to disclose

Language and crates, zero-dependency choice, test count, line counts, hardware, OS, the
high-level data flow, the demo commands, the measured 2 GiB numbers with caveats, and the
negative results. Details to withhold are listed in `16_CONFIDENTIALITY_ASSESSMENT.md`.

## 6. MIT requirements (verified from official mit.edu pages, 2026-12-20)

| Requirement | Detail | Source |
|---|---|---|
| Application components | MIT first-year application form; Secondary School Report with transcript; two teacher recommendations; SAT or ACT; English proficiency exam strongly recommended for some non-native speakers; $75 fee or waiver | mitadmissions.org/apply/firstyear/deadlines-requirements |
| Deadlines | Early Action: November 1; Regular Action: January 4. Testing deadlines differ (November 30 / December 31) | same |
| Creative portfolios | Optional, submitted via SlideRoom, due with the corresponding application cycle deadline. Only submit work that is significant to you and relevant | mitadmissions.org/apply/firstyear/portfolios-additional-material |
| Maker Portfolio | Questionnaire; up to 25 media attachments, each clearly explained; at most 2 minutes of video total; build process valued over end result; code projects must include the codebase (ideally version-controlled) AND a working demonstration (video, live, or executable); one portfolio per applicant; $10 fee, waiver by email at least 3 days before the deadline; reviewed in SlideRoom by MIT faculty/alumni with maker experience | portfolios page; FAQ blog |
| Research Supplement | Questionnaire; abstract or poster PDF if available (citation if published); nominate a research advisor/mentor/PI to submit a recommendation directly through SlideRoom; one per applicant | portfolios page |
| What MIT says it values | Match with MIT: mission alignment, collaborative and cooperative spirit, initiative, risk-taking, hands-on creativity, intensity/curiosity, balance, character | mitadmissions.org/apply/process/what-we-look-for |
| AI-assisted work | No dedicated applicant AI policy was located on the official admissions pages as of 2026-12-20. The essays page says: "Be honest, be open, be authentic" | essays-activities-academics; absence of a policy is a finding, not a permission |

These are university requirements, verified. Everything else in this document is a recommendation.

Strategic consequences:

- The **Maker Portfolio is the better fit** for this project: it is a code project with a real demo, and it does not require a mentor letter.
- The **Research Supplement requires a mentor recommendation**, which an independent developer may not have. It becomes viable only if a teacher, advisor or collaborator can honestly write one.
- Submitting source code to MIT is a disclosure to a third party with no NDA. Decide what to send (see `16_CONFIDENTIALITY_ASSESSMENT.md`).
- Both channels are optional and evaluated in context; neither substitutes for the required application.


## 7. Development progression

- 211 commits over 3 days (2026-12-17 to 2026-12-19), 188 of them feature or milestone work.
- Order: contract and scaffold -> image -> assimilation -> branches/experience -> senses/KV/VRAM -> benchmarks -> paper draft -> learning track (mostly negative) -> desktop apps.
- Each line was closed by its own kill criterion when it failed; negatives are in `docs/STATUS.md`.

## 8. Working demonstration requirements

A 2-minute unedited-capable demo:

| Time | Content |
|---|---|
| 0:00-0:15 | One-sentence problem and what is on screen |
| 0:15-0:40 | Train on a tiny dataset; show the committed method and ledger line |
| 0:40-1:05 | Answer; delete the dataset; answer again from the image |
| 1:05-1:25 | Reload in a fresh process (`image verify`): identical identity and routing |
| 1:25-1:45 | Honest result slide: arity index matches hierarchy; 1967/2048 MiB pooled |
| 1:45-2:00 | What failed and what comes next |

Record the terminal at readable size, show the deletion, never cut between deletion and answer.
If something fails, show it.

## 9. Testing methodology

226 tests at audit time (126 core, 91 environment, 7 CLI, 2 KV integration against the real
model), plus measurement protocols written next to every benchmark run. Tests cover image
corruption, ledger forgery, journal torn tails, branch isolation, KV exactness, budget
refusal, gate behavior and synthesis edge cases. The audit found three clippy warnings and
several untested heuristic-heavy CLI paths; say so.

## 10. Technical challenges (honest)

- Keeping an exact KV branch while the underlying cache is shared (refcounting, committed
  length across layers, stale handles).
- Fitting a 1.46B generator plus seven organ processes in 2048 MiB (81 MiB headroom).
- Making induction sound on a tiny budget (equivalence pruning, held-out gate).
- Avoiding self-deception: fair baselines that refuted the project's own hierarchy claim.
- Sparse-reward learning in MiniGrid, which remains unsolved.

## 11. Limitations

See `11_TECHNICAL_LIMITATIONS.md`. For the portfolio, name three: benchmark probes are small;
the 2 GiB claim is partially measured; the learner line is closed as negative.

## 12. Future development

Equal-bytes study across out-of-language families; crash-injection campaign; unified branch
identity; corrected descriptors and rerun ablations; official-size benchmarks.

## 13. What the developer personally did versus AI-assisted work

Repository evidence: heavy agentic AI assistance is visible (`AGENTS.md` governs an AI
principal engineer; `.opencode/agents` and skills; 211 commits in three days; the code style
is machine-generated Rust with inline tests). The user's role is project direction: the
contract (`GOAL.md`), constraints, hardware target, naming, decisions (`docs/DECISIONS.md`),
organ slate, environment choice, approval gates, and the choice to keep negatives.

This audit cannot determine the exact authorship boundary, and no document should invent one.
The portfolio should state it explicitly, for example: "I set the research question, the
constraints and the evaluation standards, reviewed every result, and decided what to keep;
the implementation was produced with AI coding agents under my direction." If the developer
wrote specific modules personally, name them with evidence (commits, files, timestamps).

## 14. Maker Portfolio package recommendation

- Project: the Compact Mosaic research runtime (not the companion app or the gantry UI).
- Attachments: one architecture diagram (sanitized), one results slide, the 2-minute demo video, a short write-up, and the codebase through MIT's official channel.
- Keep the "mind" framing modest: call it a memory-centric AI runtime.
- Show the negative results. They are the most credible part.
