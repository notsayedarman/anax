# Roadmap

Ordered by how much each item would change the credibility of Anax's claims. This is a plan,
not evidence: nothing here counts until a run is recorded with its protocol.

## Now (P0)

| Item | Why | Status |
|---|---|---|
| Extended equal-bytes study with a text baseline | The in-language advantage is measured; text methods had no raw-memory comparison, and out-of-language families scored 0.000 for both arms | Numeric multi-seed done; text baseline done (0.448 vs 0.000); out-of-language done |
| External reproduction | Every number comes from one machine | Blocked on a second machine |
| Descriptor ablation rerun | The geometry bug was fixed after the recorded numbers | Open |
| Unified branch identity (Mind Image + KV) | Two branch systems under one mind is an unfinished seam | Branch operations unified 2026-12-23 (one name spans both halves); storage still two objects |
| Consilience readout | Signal test failed (AUROC 0.047 vs 1.000); the head was removed and the pooled score ships | A larger labeled set is needed before any learned head returns |

## Next (P1)

- More official-scale benchmarks (the full MMLU set, GSM8K at n>=200) and confidence intervals.
- Full organ-set VRAM ownership: attribute every allocation, not only the daemon's own.
- Crash-injection campaign extended to the daemon's socket protocol and the release build.
- A text-method chunk baseline (raw text store at equal bytes).

## Later (P2)

- Shipped-tool use case: documented with a recorded two-session run (`docs/USE-CASE.md`, `scripts/demo_agent_memory.sh`); needs real users to go further.

- Equal-bytes workshop submission: drafted (`paper/EQUAL-BYTES.md`); text seeds, serialized-byte accounting and out-of-language text families are done, awaiting review.
- Negative-results study: draft 2 (`paper/NEGATIVE-RESULTS.md`) with the fresh spatial sweep and an artifact index; needs a final read before any submission.

- Learned routing or a real index that beats the explicit arity index at equal bytes.
- Richer method languages (multi-step procedures, guard conditions) with verification.
- Consolidation ("sleep") as a scheduled, ablatable mechanism.
- A second environment family behind the same bridge (Crafter, TextWorld).

## Done

- Mind Image format 3 with BLAKE3 and optional Ed25519; `.anax` extension.
- CLI-native runtime with daemon, TUI, shell, completions and installer.
- Daemon KV context with real allocation accounting (optional feature).
- Official-scale HumanEval and MMLU artifacts.
- Multi-seed and out-of-language equal-bytes artifacts.
- Crash-injection campaign over the save protocol.

## How the roadmap changes

The maintainer reorders it when evidence arrives. Negative results remove items as often as
positive ones add them - the learner line was closed that way. Proposals go through the
feature request template.
