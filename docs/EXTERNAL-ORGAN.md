# External API organ

Analysis of hosting one or more Anax organs on an external OpenAI-compatible API
instead of, or beside, local GGUF models. It informs one decision: which organ roles may
leave the machine, under which rules, and how their results may be reported.

Source records: `docs/DECISIONS.md` D3 (user survey), D4 (organ slate v1),
`docs/ARCHITECTURE.md`, `docs/LIMITATIONS.md`, `docs/PORTABILITY.md`, `GOAL.md` A13 and
section 9. Read them first; this document does not restate them.

## 1. What the project already records

- D3 records an external OpenAI-compatible endpoint as the user's main-model choice,
  an explicit user override of the local-first default, with egress limited to the
  configured endpoint and recorded per A13.
- D4 lists the main generator as an external endpoint, `0 VRAM`, `user config`,
  tier `remote`. The local demo generator stays `ibm-granite/granite-4.0-h-1b` Q4_K_M.
- The agent (`anax agent chat`) already talks to an OpenAI-compatible endpoint read from
  config (`agent_base_url`, `agent_model`, `agent_api_key_env`), per D17/D21.
- `docs/LIMITATIONS.md` already states that external API calls are egress and that
  dataset rows sent there need consent.

So an API organ is not a new architecture. This document analyzes its consequences per
role.

## 2. The endpoint observed in this session

Inventory of what the endpoint exposed when this document was written. It is a
point-in-time observation, not a contract; providers change model lists without notice.

- A router model `auto` that picks a backend itself.
- `claude-*-4-5` named slots, routed by the provider to `nvidia/nemotron-3-ultra-550b-a55b`,
  `nemotron-3.5-super-vl-120b-a12b` and `nemotron-3.5-lightning-30b-a3b`.
- `bigcode/starcoder2-15b`.
- A separate embeddings endpoint.

Two facts matter for this analysis:

1. A name is not a model. The `claude-*-4-5` slots resolve to Nemotron backends. A caller
   that pins a name does not pin the weights behind it.
2. `auto` removes even the name. Two identical requests can land on different backends.

No capability claim about any of these models is made here. Nothing was measured for this
document.

## 3. Pros

- **Capability.** Larger hosted models can do language jobs that the 1B local organ cannot:
  long-form explanation, planning, code synthesis. This raises the ceiling of the model
  roles in the generator pipeline (`docs/ARCHITECTURE.md`).
- **No local VRAM.** A remote organ has `0 VRAM` (D4). The 2 GiB envelope stays with the
  local organs instead of being shared with a larger generator.
- **Speed of iteration.** Swapping a model is a config change, not a download, a quantize
  step or a llama.cpp rebuild. Experiments that are blocked by local model size become
  cheap to try.
- **Portability of capability.** HTTP works on every platform in
  `docs/PORTABILITY.md`, including the ones where the llama.cpp build is the hard part.
- **A code-specialized option.** The router offers a code model ID; useful for the
  code-generating roles, subject to the verification rules in section 5.

## 4. Cons

- **Egress of user data.** Every prompt, every retrieved facet, every dataset row leaves
  the machine. The Mind Image is the product; sending its content to a provider exposes
  it. This is the dominant cost.
- **Non-reproducibility.** Provider updates, router choice and `auto` can change behavior
  under the same request. A number measured today may not reproduce tomorrow, and the
  cause is outside this repository.
- **Cost and rate limits.** Calls are metered and throttled. A long feed or benchmark can
  fail mid-run on a limit, which biases the surviving rows. Budget must be recorded per
  run.
- **Benchmark contamination.** Public benchmark items are almost certainly in the
  training data of large providers. A high score cannot be read as generalization, and
  contamination cannot be checked from here.
- **Latency.** Each call pays a network round trip plus queueing. The project's priority
  is "2 GiB fit + speed" (D3); a remote organ trades VRAM for latency.
- **Dependency.** No network, no key, or a provider outage means no organ. The local-first
  demo must keep working without any of it.
- **Opacity.** Weights, tokenizer, context limit, and even the backend behind a name are
  not observable from here. Only the response is.

## 5. What it changes for the project's claims

The rule (from `docs/LIMITATIONS.md` and Appendix D of `GOAL.md`): a capability number
measured with an API organ describes that organ, never Anax's method-memory contribution.

- A score produced through the API is reported with the organ named: provider, model ID
  as requested, backend if known, date, and request parameters. It is labeled as an organ
  number.
- The Anax contribution is measured only as a difference with the organ held fixed:
  same endpoint, same model, same date, with and without memory. If the organ changes
  between arms, the comparison is void.
- `auto` and routed slots are not acceptable for an A/B arm. Pin the most specific model
  ID available and record the routing fact if the name resolves elsewhere.
- Contaminated benchmarks are reported as organ context at most, never as evidence for a
  method claim.
- Every run that uses the API writes `protocol.txt` next to its numbers, per the project
  convention, including endpoint class, model ID, date, and what data was sent.

## 6. Privacy and consent: A13

A13: local first, egress explicit. Declare data read and destination; loopback only;
consent per service; secrets from keychain or env, scrubbed from logs. Test: an egress
audit for every external call site.

Applied to an API organ:

- **Declare before sending.** Each call site names what it reads (for example: a user
  prompt, a retrieved facet, a dataset row) and where it goes (the configured base URL).
- **Consent per service.** Enabling the endpoint once is not consent for every data
  class. Sending Mind Image content or dataset rows is a separate, explicit consent, and
  the default is no.
- **No implicit fallback.** A failed local organ must not silently fall back to the API.
  That would be egress without consent and a silent capability change.
- **Audit trail.** Every external call site appears in the egress audit with its
  declaration, so a new one cannot appear unnoticed.
- **Data minimization.** Send the smallest unit that does the job. Prefer a redacted or
  excerpted row over a whole compartment.

### Key handling

- The key lives in an environment variable named by config (`agent_api_key_env`, default
  `MOSAIC_API_KEY`), or in a keychain. `anax setup api --key-env VAR` writes only the
  variable name, never the key.
- Never write the key into the repository, the Mind Image, `protocol.txt`, reports,
  agent session JSONL, or shell history. The Mind Image is not encrypted.
- Never print or log the key. Log lines that could contain it are scrubbed, and the
  audit checks that.
- One key per service and per person; rotate on suspicion. A shared key makes the audit
  useless.
- The endpoint URL is configuration too: record it in the run protocol, not in a commit.

## 7. Roles: what may leave the machine

| Role | External API | Why | Keep local |
|---|---|---|---|
| Generator (planner, explainer) | Reasonable | Heavy language work, no local VRAM, output is a candidate that local checks still verify | The demo path and the offline default |
| Generator (method induction) | Only as a candidate source | Committed methods need held-out and execution verification; the API only proposes | Verification, commit/quarantine |
| Embedding | Hot path: no. Cold/eval: with consent | Stored facet text is Mind Image content; embedding it remotely exports the memory | The hot embedding organ and all stored-content indexing |
| Reranker | Reasonable as a cold quality tier | Ranking is advisory; the local reranker covers the hot path | The hot path |
| Verifier / judge | Last resort only | Verification is the project's core claim; an opaque remote judge is not independent evidence | Exact checks, execution, held-out tests first |

Short summary per role:

- **Generator.** Good fit, with the caveat that its output is never trusted, only
  verified. This matches D4's remote main generator.
- **Embedding.** Bad fit for anything stored, because the export is the memory itself.
  Acceptable for evaluation of embedding quality on consented data.
- **Reranker.** Acceptable as a quality tier when the rows are consented; the local
  organ stays the default.
- **Verifier.** Weakest fit. The judge ladder is held-out, execution, counter-evidence,
  then model. An API model can fill the last rung only, and never be the only check
  before a commit.

## 8. Recommendation

1. Keep the API organ for the generator roles that need capability, as D4 already
   records, behind explicit configuration and per-service consent.
2. Keep embeddings of stored content, the hot reranker, and every commit-blocking check
   local.
3. Allow the API for cold quality comparisons and the model rung of the judge, with the
   organ held fixed across arms.
4. Record every run: endpoint class, requested model ID, backend if known, date, data
   sent, consent reference, cost.
5. Never let a local failure fall back to the API silently.

## 9. Open questions

- Which roles need a streaming interface, and does the endpoint support it? (The agent
  already streams, per D21.)
- What is the provider's retention policy for prompts and embeddings? Unknown from here;
  it must be answered before any Mind Image content is sent.
- Does the embeddings endpoint expose a stable model ID? Not recorded in this session.
- What budget and rate limits apply? Not measured.

## 10. Evidence table

| Claim | Source | Confidence |
|---|---|---|
| External endpoint is an allowed user override | D3 | Recorded decision |
| Main generator may be remote at 0 VRAM | D4 | Recorded decision |
| Router offers the listed model IDs and an embeddings endpoint | This session's endpoint listing | Observed, changes without notice |
| `claude-*-4-5` slots route to Nemotron backends | This session's endpoint listing | Observed |
| No API capability was measured | This document | N/A |

```
Produced by: technical-report-specialist
Consumed by: hub
Artifact: docs/EXTERNAL-ORGAN.md
Interface: role table (generator, embedding, reranker, verifier), A13 consent and key rules, recommendation list
Final decision owner: hub
```
