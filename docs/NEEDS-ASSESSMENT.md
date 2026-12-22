# Needs assessment

Status: historical requirements, rewritten 2026-12-22 with what they produced. Taken from
the user on 2026-12-17 for the open-ended learning direction.

## Answers at the time

| Topic | Answer |
|---|---|
| Project home | Extend Anax (reuse Mind Image, ledger, sandbox, planner) |
| Compute | This laptop only: i7-8550U, MX150 2 GiB, 15 GiB RAM, no cloud |
| Plasticity | Memory + programs; base weights frozen |
| First environment | Delegated to the builder: "pick best harness, make it possible to learn everything" |
| Autonomy | Full inside the sandbox; external or irreversible actions gated |
| Success | Research paper plus a working agent |
| Horizon | Research prototype in weeks |
| Evaluation | Learning-progress metrics and standard benchmarks |
| Model sources | Local models; the user's OpenAI-compatible API key allowed |

## What each requirement produced

| Requirement | Outcome |
|---|---|
| Reuse the Mind Image | Done: methods, maps and claims are stored as facets with a ledger |
| Laptop-only compute | Honoured: CPU inference is the measured fast path; the MX150 is slower for the 1B model |
| No weight training | Honoured: memory, methods, tables and small heads only |
| Full sandbox autonomy | Partial: bwrap for code execution, path sandboxes for tools, permission gate for irreversible actions |
| Research paper | Draft with a dated addendum (`paper/PAPER.md`), not peer reviewed |
| Working agent | Partial: the map policy navigates single-room mazes perfectly and multi-room partly; the RL learner line is closed as negative |
| Standard benchmarks | Fifteen contract benchmarks reported; HumanEval (164) and MMLU (500) at official scale |
| API key allowed | Used only by explicit user configuration; egress is never implicit |

## Environment harness

MiniGrid (`Farama-Foundation/Minigrid`, MIT) with a Gymnasium adapter was chosen because
its observations are symbolic and cheap, its missions are procedurally generated, seeds are
deterministic, and records are exact. BabyAI adds instruction-following tasks. The adapter
means other environments (Crafter, TextWorld, ARC tasks) can plug in without changing the
learning loop.

Considered and deferred: Crafter (pixel-based, heavier), XLand-MiniGrid (JAX stack
questionable on this laptop), NetHack (too heavy), TextWorld (no perception).

## Implications, still valid

- "Learn everything" means general learning machinery over pluggable environments, not
  unbounded capability on a 2 GiB laptop.
- Autonomy is sandbox-scoped; network egress is an external action that needs consent.
- Program induction and verified memory carry the learning; no weight training.
- A weeks-scale prototype means one sharp claim, not a full mind.

## Open decisions carried forward

1. Representation: object-centric slots with inventory versus a richer symbolic state.
2. Discovery loop: hypothesis registry and experiment authorization schema.
3. Evaluation protocol: learning curves, transfer to held-out missions, MDL compression.
4. First capability to target: perception/binding, causal experiments, or language
   grounding.
