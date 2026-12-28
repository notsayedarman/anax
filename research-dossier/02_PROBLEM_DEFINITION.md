# 02 - Problem definition

## 1. The problem the project actually attacks

Independently restated, the project asks:

> Under a fixed, small compute budget (2 GiB VRAM, 8 GiB RAM, one laptop, no cloud),
> can a local AI system acquire new reusable competencies from data and experience,
> keep them across restarts and memory branches, and answer from what it kept even
> after the original data is gone - while never updating the base model's weights?

This decomposes into six subproblems, and the repository addresses each with a distinct
mechanism:

| Subproblem | Question | Mechanism in the repo | Maturity |
|---|---|---|---|
| Representation | Where does learned knowledge live? | Mind Image: versioned binary container of typed facets + ledger | Implemented, tested |
| Acquisition | How is knowledge induced from data? | Assimilation: bounded enumerative synthesis + MDL + equivalence pruning | Implemented for tiny languages |
| Trust | How is bad knowledge kept out? | Held-out verification, commit/quarantine, chained ledger | Implemented; unit-level ablation only |
| Persistence | How does knowledge survive crashes, reload, forks? | Atomic save, WAL journal, branches, KV state save/restore | Implemented, tested |
| Resources | How does it fit on 2 GiB? | VRAM budget table, residency state machine, sense pooling | Implemented; partially measured |
| Experience | Does interaction improve knowledge? | Feedback re-induction, RL learners, spatial memory | Mixed: image-level yes; RL learner mostly negative |

## 2. Motivation as stated by the project

The project contract (`GOAL.md`) argues that small local minds cannot update weights per
task, so the primary learned artifact should be an executable, verified method stored in a
persistent image ("memory is the architecture; the model is one component"). The base
model is treated as one organ among several; identity, methods, evidence and policy live
in the image.

This is a coherent engineering thesis even if the project name or the "mind" vocabulary is
set aside. It is closest in spirit to a persistent, verified program library with
provenance, served alongside a frozen model.

## 3. What limitations motivated it

- Weight fine-tuning is expensive and does not fit the 2 GiB envelope; adapters are
  deferred by decision (`docs/DECISIONS.md` D8: memory-only this run).
- Retrieval-augmented generation keeps raw chunks, not verified executable knowledge.
- Model files are opaque; a "mind" needs identity, provenance and branchable state.
- Local inference has a hard VRAM ceiling; organs must be placed and pooled explicitly.

## 4. Operating principle

1. Turn data into candidate executable methods.
2. Test them on held-out rows.
3. Admit only what passes; quarantine the rest with a recorded reason.
4. Store admitted methods in a checksummed, versioned image with a chained ledger.
5. Route queries deterministically to the first applicable verified method.
6. Treat memory as branchable state, and every resource as explicitly placed.
7. Keep a human-auditable record of every adoption.

## 5. Scope boundaries the repository itself declares

- One user, one machine, Linux only; no multi-tenancy.
- No weight training this run.
- No cloud; an OpenAI-compatible endpoint is a user-configured egress exception.
- Senses are small frozen models, pooled.
- The external LLM is an organ, not the identity.

## 6. What would count as solving the problem

The project's acceptance criteria (`GOAL.md` section 14) are a reasonable operationalization:
verified methods from a named dataset, answering with the source removed, identical identity
and routing after reload, running under 2 GiB VRAM, experience improving a metric, creative
output from adopted knowledge, all 15 benchmarks reported, tests, paper with claim and
ablation, documented Apache-2.0 repo.

The audit's finding (see `10_IMPLEMENTATION_AUDIT.md` and `11_TECHNICAL_LIMITATIONS.md`) is
that the plumbing criteria are largely met at small scale, while the capability and
learning criteria are met only narrowly: arithmetic and simple text transforms, a
prototype learner with mostly negative results, and benchmark probes that measure the base
model rather than the invention.
