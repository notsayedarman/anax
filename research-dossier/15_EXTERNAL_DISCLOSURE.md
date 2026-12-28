# 15 - External disclosure presentation (Version B)

A sanitized description suitable for a university application, website or short talk. It
explains the problem, the demonstrated capabilities and the validated results without
revealing the proprietary mechanisms listed in `16_CONFIDENTIALITY_ASSESSMENT.md`.

## 15.1 Ready-to-use external summary (~350 words)

> **Compact Mosaic: memory-centric learning on a 2 GiB GPU**
>
> Most AI systems improve by changing billions of weights. That is expensive, opaque, and
> impossible on a laptop GPU with two gigabytes of memory. I am building an alternative:
> a local AI runtime whose primary learned artifact is memory - verified, executable
> knowledge stored in a versioned, checksummed image - while the language model stays
> frozen.
>
> The system is written in Rust with no external crate dependencies in its four core
> crates. It learns small programs from examples (numeric expressions and text
> transformations), checks them on data withheld from the learner, and commits only what
> passes; failures are quarantined with a recorded reason in an append-only ledger. The
> result is a single inspectable file that answers queries after the original dataset is
> deleted. I demonstrated this end to end: a method learned from arithmetic rows answered
> `3,9 -> 12` after the source file was removed, and a text method answered `item-42 -> 42!`.
>
> The same runtime treats memory as branchable state across restarts, and I verified that
> llama.cpp sequence state restores bit-exactly in Rust: the next-token logits are identical
> across a restore, and two forks from one snapshot diverge independently. On my MX150 I
> measured the full organ pool - a 1.46B language model plus vision, hearing, speech, JEPA,
> embedding, VAD and reranker processes - at 1967 MiB of the 2048 MiB budget.
>
> I report negative results with the same care as positive ones. A hierarchical lookup
> looked 2.5x faster than a flat scan, but a plain arity index matched it exactly, so I
> attribute the gain to partitioning, not hierarchy. Several learned-memory schemes for a
> small RL agent failed to beat an exact table, and I closed that line instead of tuning it.
>
> The project is documented with an arXiv-style draft paper, reproducible protocols, 226
> passing tests, and an audit trail of what is proven versus what is still a probe.

## 15.2 Per-item disclosure analysis

| Item | What it discloses | IP it could reveal | Useful? | Necessary? | Decision |
|---|---|---|---|---|---|
| Problem framing ("memory instead of weights") | High-level thesis | Nothing specific; it is a published research direction | Yes | Yes | Disclose |
| "Rust runtime, zero-dep core crates" | Engineering competence | Nothing | Yes | Yes | Disclose |
| "Learns small programs from examples and verifies them" | The general approach | Common knowledge (synthesis + validation) | Yes | Yes | Disclose |
| "Answers after the source dataset is deleted" | Demonstrated capability | The source-removal guarantee | Yes | Yes | Disclose, with the demo |
| "Versioned, checksummed image with an append-only ledger" | Design concept | The internal format and ledger construction | Yes | Partly | Disclose at concept level; withhold the format |
| "Bit-exact KV restore and independent forks" | Verified capability | Adapter internals | Yes | Yes | Disclose the result; withhold implementation |
| "1967 MiB eight-organ pool" | Measured capability | Measurement scripts and organ slate | Yes | Yes | Disclose with the caveat |
| "Arity index matches hierarchy" | Scientific honesty / negative result | The ablation design | Yes | Yes | Disclose |
| Exact induction algorithm, constants, pruning, thresholds | Method internals | Core proprietary mechanism | Marginal | No | **Withhold** |
| Descriptor designs and spatial policy heuristics | Method internals | Core proprietary mechanism | Marginal | No | **Withhold** |
| `.mosaic` binary layout, journal protocol | Implementation | Core proprietary mechanism | No | No | **Withhold** |
| Raw `reports/` and the full ledger contents | Data | Benchmark artifacts and decision history | No | No | **Withhold** |
| Uncommitted working-tree diff | Future work | Unreleased mechanisms | No | No | **Withhold** |
| Negative-results list in full | Research strategy | Where the field is stuck and what was tried | Partly | No | Summarize one or two; keep the full record private |

## 15.3 What a sanitized demo can show

A 3-5 minute terminal demo in a temporary directory:

1. `image init` / `image show`: an empty versioned image.
2. `assimilate` on 20 arithmetic rows: one committed method, one ledger line.
3. `ask 3,9 -> 12`; move the CSV away; `ask 3,9 -> 12`.
4. `assimilate-text` on 12 rows; `apply-text item-42 -> 42!` after removing the TSV.
5. `image verify`: identity and routing identical after reload.
6. A one-slide honest result: "2.53x fewer evaluations vs flat, but an index matches it; so the claim is the partition, not hierarchy."
7. A one-slide VRAM plot: 1967 MiB peak of 2048 MiB.

This shows capability and scientific honesty without showing the induction engine,
descriptor design or image format.

## 15.4 What not to send to a university

- The full source tree, the private GitHub remote, or the `.mosaic` images.
- The internal dossier directory (this document set includes Version A material).
- API keys or endpoint configuration (none are in the repository; `MOSAIC_API_KEY` is read from the environment only).
- Any dataset or model weights that carry third-party licenses.

## 15.5 Facts a university evaluator can verify independently

- The public-facing description, demo and paper abstract.
- The measured numbers, with their caveats, if the author chooses to share the report subset.
- The code quality claim can be evidenced by a small agreed excerpt or a live session rather than the whole repository.

## 15.6 Note on confidentiality

Submitting material to MIT or any university is **not** equivalent to an NDA and does not
create confidentiality obligations. Treat everything submitted as potentially public.
