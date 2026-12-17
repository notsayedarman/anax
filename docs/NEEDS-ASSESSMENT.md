# Needs assessment

Date: 2026-12-17. Taken from the user for the open-ended learning direction.

## Answers

| Topic | Answer |
|---|---|
| Project home | Extend Compact Mosaic (reuse Mind Image, ledger, sandbox, planner) |
| Compute | This laptop only: i7-8550U, MX150 2 GiB, 15 GiB RAM, no cloud |
| Plasticity | Memory + programs; base weights frozen |
| First environment | User delegated the choice: "pick best harness, make it possible to learn everything" |
| Autonomy | Full autonomy inside the sandbox; external or irreversible actions stay gated |
| Success | Research paper plus a working agent |
| Horizon | Research prototype in weeks |
| Evaluation | Both learning-progress metrics and standard benchmarks |
| Model sources | Local models; the user's OpenAI-compatible API key allowed |

## Chosen environment harness

**MiniGrid** (`Farama-Foundation/Minigrid`, MIT) with a **Gymnasium** adapter.
Reasons: symbolic observations (cheap at 2 GiB), thousands of procedurally generated
missions, deterministic seeds, exact action/observation records, text observations for the
language path, and a tiny Python dependency. BabyAI (shipped with MiniGrid) adds
instruction-following tasks. The adapter means later environments (Crafter, TextWorld, ARC
tasks) plug in without changing the learning loop.

Considered and deferred: Crafter (pixel-based, heavier), XLand-MiniGrid (open-ended rule
generation, but a JAX stack on this laptop is questionable), NetHack (too heavy),
TextWorld (no perception).

## Implications

- "Learn everything" means general learning machinery over pluggable environments, not
  unbounded capability on a 2 GiB laptop. Capability is bounded by compute; the machinery is
  what generalizes.
- Autonomy is sandbox-scoped. Network egress (API calls) is an external action: consent per
  service, recorded in the ledger (A13).
- Program induction and verified memory carry the learning; no weight training.
- Weeks-scale prototype means one sharp claim, not a full mind: pick one learning mechanism
  and ablate it.

## Open decisions

1. Representation: object-centric slots vs monolithic latent. Default: object-centric with a
   predictive (JEPA-style) objective.
2. Discovery loop: hypothesis registry and experiment authorization schema.
3. Evaluation protocol: learning curves, transfer to held-out missions, MDL compression.
4. First capability to target: perception/binding, causal experiments, or language grounding.
