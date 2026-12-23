# Documentation index

Anax keeps its documentation in the repository as Markdown. This page is the map: what
exists, who it is for, which documents are current, and which are records that must not be
rewritten.

## Audiences

| Audience | Wants to |
|---|---|
| Newcomer | understand what Anax is, build it, run the demo |
| Maintainer | change the engine without breaking its invariants |
| Operator | install, configure and diagnose it on one Linux machine |
| Researcher | see what was measured, what failed and what it means |
| Decision-maker (portfolio, admissions, collaborator) | judge maturity and contribution honestly |

## Document types

| Type | Job | Never contains |
|---|---|---|
| Entry | What this is and how to start | Internals |
| Guide | Step-by-step operation | Speculation |
| Explanation | Why the system is shaped this way | Unverified numbers |
| Reference | Canonical vocabulary and contracts | Narrative history |
| Evidence | Measured numbers and their caveats | Claims without an artifact |
| Assessment | What holds and what does not | Optimism not backed by evidence |
| Record | History that must not be rewritten | Retroactive renaming of the past |
| Research note | One line of investigation and its outcome | Current product claims |
| Paper | The academic write-up | Unlabeled probes |
| Contribution guide | Rules for agents and contributors | Product documentation |

## The tree

| Path | Type | Audience | State |
|---|---|---|---|
| `README.md` | Entry | everyone | current |
| `AGENTS.md` | Contribution guide | agents, maintainers | current |
| `docs/index.md` | Entry (this map) | everyone | current |
| `docs/ARCHITECTURE.md` | Explanation | maintainers | current |
| `docs/GLOSSARY.md` | Reference | maintainers | current |
| `docs/LIMITATIONS.md` | Assessment | researchers, decision-makers | current |
| `docs/STATUS.md` | Assessment | maintainers | current, updated with dated notes |
| `docs/BENCHMARKS.md` | Evidence | researchers | current, updated with dated notes |
| `docs/INSTALL.md` | Guide | operators, newcomers | current |
| `docs/PORTABILITY.md` | Explanation | maintainers, operators | current |
| `docs/PUBLISHING.md` | Guide | maintainer | current |
| `docs/EXTERNAL-ORGAN.md` | Analysis | maintainers | current |
| `docs/PROBLEMS-ADDRESSED.md` | Analysis | researchers | current |
| `docs/BENCHMARK-CRITIQUE.md` | Assessment | researchers | current |
| `docs/USE-CASE.md` | Explanation | users, maintainers | current |
| `docs/SETUP.md` | Guide | operators | current |
| `docs/REPRODUCIBILITY.md` | Guide | operators, reviewers | current |
| `docs/DECISIONS.md` | Record | maintainers | append-only history |
| `docs/MILESTONES.md` | Record | maintainers | append-only history |
| `GOAL.md` | Record (project contract) | maintainers | historical, M0 text preserved |
| `docs/BELIEF-PLANNER.md` | Research note | researchers | historical design with a dated note |
| `docs/LEARNER-DESIGN.md` | Research note | researchers | historical design with a dated note |
| `docs/SPATIAL-MEMORY.md` | Research note | researchers | current feature note |
| `docs/NEEDS-ASSESSMENT.md` | Research note | maintainers | historical requirements |
| `docs/report-hashes.sha256` | Evidence manifest | reviewers | regenerated from `reports/` |
| `paper/PAPER.md`, `paper/PAPER.pdf` | Paper | researchers | draft with a dated addendum |
| `paper/NEGATIVE-RESULTS.md` | Paper | researchers | draft 2, submittable after review |
| `paper/EQUAL-BYTES.md` | Paper | researchers | workshop-style draft |
| `presentation/anax.html`, `.pdf`, `.mp4` | Presentation | decision-makers | current |
| `presentation/video/` | Presentation source (HyperFrames) | maintainers | current |

## Repository-level documents

| Path | Type | Audience | State |
|---|---|---|---|
| `CONTRIBUTING.md` | Contribution guide | contributors | current |
| `CODE_OF_CONDUCT.md` | Policy | contributors | current |
| `SECURITY.md` | Policy and process | reporters, maintainers | current |
| `MAINTAINERS.md` | Governance | everyone | current |
| `CONTRIBUTORS.md` | Recognition | everyone | current |
| `CHANGELOG.md` | Release notes | users | current |
| `ROADMAP.md` | Plan | users, contributors | current |
| `docs/DEPENDENCIES.md` | Reference | reviewers, packagers | current |
| `branding/BRAND.md` | Reference | designers, maintainers | current |
| `packaging/README.md` | Guide | maintainers, packagers | current |
| `.github/ISSUE_TEMPLATE/`, `.github/PULL_REQUEST_TEMPLATE.md` | Templates | contributors | current |

## Migration record

Every document found in the repository is classified. "Record" documents keep their
original names and wording; dated notes are added instead of edits.

| Document | Action | Reason |
|---|---|---|
| `README.md` | rewritten | Entry point; must reflect the CLI-native product |
| `AGENTS.md` | rewritten | Build/run commands changed with the CLI and daemon |
| `docs/ARCHITECTURE.md` | rewritten | It described an HTTP server and a web app that no longer exist |
| `docs/GLOSSARY.md` | kept (written 2026-12-22 during the naming pass) | Already current and linted |
| `docs/LIMITATIONS.md` | rewritten | Several limitations were fixed or re-measured since the first version |
| `docs/STATUS.md` | kept as an assessment with dated corrections | Historical claims are part of the record |
| `docs/BENCHMARKS.md` | kept as evidence with dated rerun notes | Original rows stay; reruns are appended |
| `docs/DECISIONS.md` | record | Append-only; old names stay in old entries |
| `docs/MILESTONES.md` | record | Append-only history |
| `GOAL.md` | record | Contract preserved with dated rename notes |
| `docs/SETUP.md` | rewritten | Commands changed |
| `docs/REPRODUCIBILITY.md` | kept (written 2026-12-22) | Current |
| `docs/BELIEF-PLANNER.md` | research note | Design history with a dated correction |
| `docs/LEARNER-DESIGN.md` | research note | Design history with dated corrections |
| `docs/SPATIAL-MEMORY.md` | research note | Updated name; numbers remain probes |
| `docs/NEEDS-ASSESSMENT.md` | research note | Updated name; historical requirements |
| `paper/PAPER.md` | paper | Draft plus dated addendum; never silently modernized |
| `presentation/*` | presentation | Regenerated under the current name |

## Maintenance rules

1. A number in a document names the artifact that produced it, or it is removed.
2. Historical records are never rewritten. Add a dated note; keep the old text.
3. A document that describes the current system is updated in the same change that alters it.
4. Names follow `docs/GLOSSARY.md`; the naming lint (`scripts/naming_lint.sh`) covers public Rust names.
5. Raw artifacts stay in `reports/` (gitignored); `docs/report-hashes.sha256` fingerprints them.
6. A document that no longer answers its audience's question is retired, not left to rot.
