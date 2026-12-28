# 16 - Confidentiality and intellectual property assessment

Internal document (Version A). Not for publication.

## 16.1 Asset inventory

| Asset | Where | Owner / license | Sensitivity |
|---|---|---|---|
| Rust/Python/TS source | private GitHub `notsayedarman/compact-mosaic` + working tree | Sayed Arman (Apache-2.0 LICENSE) | High |
| Design documents, decisions, status, paper | repository | same | High |
| Raw benchmark reports | `reports/`, gitignored locally | same | High (method history) |
| Mind Images (`mind.mosaic`, `mind-nemotron.mosaic`) | repository root | same | High (methods + ledger) |
| Base and organ models | `models/`, gitignored | third-party permissive licenses (D4) | Not owned |
| Datasets | `data/`, gitignored | third-party (research use for LoCoMo, etc.) | Not owned |
| API key | environment only (`MOSAIC_API_KEY`) | user | Secret; not in repo (verified by pattern scan) |

## 16.2 What is genuinely proprietary

1. The specific implementation: induction heuristics, equivalence pruning, probe construction, descriptor designs, spatial policy, journal protocol, image format, test suite.
2. The negative-results record and the decision history - commercially and scientifically valuable because they say where the field is stuck.
3. The uncommitted working-tree changes.
4. The measured benchmark artifacts and protocol files.

## 16.3 What is not proprietary

- The ideas with extensive prior art: verified program synthesis, MDL ordering, memory-augmented inference, KV paging/branching, allocentric mapping, world models, JEPA encoders, epistemic ledgers (see `07_LITERATURE_REVIEW.md`).
- Generic Rust patterns, standard library containers, llama.cpp itself.
- The frozen models and third-party datasets.

Ideas as such are generally not protectable; only a specific expression or a patented
invention is. The combination could in principle be a patentable systems invention, but the
prior-art density is high and no patent search has been done.

## 16.4 Legal posture

- **License**: Apache-2.0 is already declared in `LICENSE`/`NOTICE`. Apache-2.0 includes a
  patent grant when the work is distributed. While the repository stays private, there is
  no distribution; sharing source with a third party may count as one depending on the
  terms.
- **Trade secret**: protection requires reasonable secrecy measures. The repository is
  private, which helps. Sending source to a university without an NDA could weaken secrecy.
  The university context makes NDAs unrealistic.
- **Patent**: public disclosure (preprint, website, demo) may bar patentability in many
  jurisdictions. If the author wants to keep that option, consult a patent professional
  before publishing, not after.
- **Copyright**: automatic on the source. The license governs use once distributed.
- **Third-party obligations**: model and dataset licenses (Apache-2.0, MIT, BSD, research
  use) must be respected when publishing demos or artifacts. Weights and datasets must not
  be redistributed without checking each license.
- **API key/endpoint**: the key is read from the environment and passed via stdin to curl;
  never argv, never disk (verified in `feed_cmd.rs`). Dataset rows sent to the external
  endpoint are an egress event that needs the data owner's consent (A13).

This is an assessment, not legal advice.

## 16.5 Disclosure-channel risk matrix

| Channel | Confidentiality | IP risk | Recommendation |
|---|---|---|---|
| Private repo | High | Low | Keep |
| MIT Research Supplement (abstract + paper) | None | Medium (method details) | Sanitized abstract only (`15_EXTERNAL_DISCLOSURE.md`) |
| MIT Maker Portfolio (documentation, code?) | None | High if full source | Sanitized description, demo video, no source |
| Personal portfolio site | Public | Medium | Sanitized summary |
| arXiv preprint | Public, irrevocable | High (patent bar, trade secret loss) | Deliberate decision; publish only the defensible claim |
| Conference submission | Public if accepted | High | Same |
| Conversation with a researcher | Depends on trust | Medium | High-level only |
| Open-sourcing the repo | Public | Total | Only if the goal is open research |

## 16.6 Strategic options

1. **Open-research path**: publish a sanitized preprint now, keep the repo private until the paper is stable, then open it. Consistent with Apache-2.0 and the stated research/college goal. The trade secret is sacrificed deliberately.
2. **Trade-secret path**: keep everything private, submit only a high-level abstract to universities, pursue commercialization or licensing. Requires discipline about every disclosure, including demos and conversations.
3. **Hybrid**: publish the sanitized result (equal-bytes method vs raw memory) while keeping the learner, descriptors and spatial policy private. This is the recommended default given the current evidence: the disclosed part is publishable and the withheld parts are not yet validated anyway.

The current evidence supports option 3 best: the strongest validated result (method vs chunks at equal bytes) can be described publicly without revealing the induction engine, while the unfinished learning track stays private.

## 16.7 Concrete recommendations

1. Keep this `research-dossier/` directory private; it contains Version A material.
2. Send MIT only the sanitized summary, a demo video and the public-safe numbers.
3. Decide on patent interest **before** any public preprint; if unsure, ask a professional.
4. Do not include `.mosaic` images, `reports/`, or the API endpoint configuration in any application material.
5. Record every external disclosure (date, recipient, content) in the ledger of this dossier.
6. If the repo is ever opened, do it after the paper is posted, with a NOTICE update and a license review of third-party assets.
