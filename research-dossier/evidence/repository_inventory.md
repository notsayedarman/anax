# Repository inventory and investigation ledger

Honest record of what was inspected, how, and what was not. "First-hand" = read or run by
the principal investigator in this audit. "Delegated" = fully read by a specialist subagent
whose report is cited. "Partial" = specific ranges or symbols only. "Not inspected" is
declared rather than hidden.

## Summary

| Area | Files / size | Status |
|---|---|---|
| `crates/mosaic-core/src` | 21 modules, 6,691 lines | First-hand: all 21 files read in full |
| `crates/mosaic-env/src` | 8 modules, 3,826 lines | Delegated full read + first-hand: `lib.rs`, `qlearning.rs`, `rmax.rs`, `controller.rs` full; `spatial.rs` key ranges; `world_model.rs` key ranges |
| `crates/mosaic-cli/src` | 7 modules, 3,443 lines | First-hand: all 7 modules read (`env_cmds.rs` across three ranges); `map-image save/load` executed |
| `crates/mosaic-kv` | `lib.rs` 165, `shim.cpp` 97, `build.rs`, `tests/kv_exact.rs` 86 | First-hand: all read; tests executed against the real model |
| `scripts/` | 17 files, 1,468 Python lines | Partial: `minigrid_bridge.py`, `eval_mcq.py`, `common.py`, `eval_humaneval.py`, `eval_arc_agi.py`, `make_paper_pdf.py` read; the rest not |
| `docs/` | 12 documents | First-hand: `ARCHITECTURE`, `DECISIONS`, `LIMITATIONS`, `STATUS`, `BENCHMARKS`, `MILESTONES`, `SPATIAL-MEMORY`, `LEARNER-DESIGN`, `BELIEF-PLANNER`, `NEEDS-ASSESSMENT`, `SETUP` read in full |
| `docs/superpowers/` | 1 plan, 2 specs | Partial: companion design spec head only |
| `paper/` | `PAPER.md` 402 lines, `PAPER.pdf` | First-hand: `PAPER.md` full; PDF not read (generated from md) |
| `GOAL.md`, `README.md`, `AGENTS.md`, `LICENSE`, `NOTICE` | - | First-hand |
| `apps/` | 8,043 TS/TSX lines, three apps | Partial: manifests, portfolio README, gantry tree, companion design spec head; application code not audited |
| `experiments/kvprobe` | C++ probe + build script | Not inspected (its results are recorded in M6 and the Rust adapter supersedes it) |
| `.opencode/` | agent and skill definitions | Listed only; these are the harness's own config, not the project |
| `models/`, `tools/`, `data/`, `target/` | 2.2 GB + 1.1 GB + 99 MB + 301 MB | Local gitignored assets; not enumerated file by file |
| `reports/` | 123 entries, 3.0 MB | Sampled: ablate-fair, vram-pooled, spatial-mcts, eval-hellaswag, mmlu, gsm8k, humaneval, locomo, arc-agi, ppl, swebench |
| `.mosaic` images | `mind.mosaic` (v44), `mind-nemotron.mosaic` (v218) | Inspected with `image show`, `image verify`, `ablate-image` |
| Git | 211 commits, 3 days; working tree has 19 modified files plus untracked source and apps not in HEAD | History summarised; uncommitted diff stat inspected |

## Commands actually run in this audit

- `cargo test -p mosaic-core` -> 126 passed
- `cargo test -p mosaic-env -p mosaic-cli` -> 91 + 7 passed
- `cargo test --workspace` -> KV integration tests executed against the real GGUF: 2 passed;
  all doc tests 0
- `cargo clippy --workspace --all-targets` -> 3 warnings (not clean under `-D warnings`)
- `mosaic-cli image show/verify` on both images -> ledger OK, PASS
- `mosaic-cli ablate-image --image mind.mosaic` -> ratio 1.000 (one arity present)
- `mosaic-cli assimilate/ask` and `assimilate-text/apply-text` in `/tmp/opencode/mosaic-verify`,
  with the source files renamed away between calls -> answers 12 and 42! from the image
- `mosaic-cli map-image save/load` on `MiniGrid-Empty-5x5-v0` -> identical signature after reload
- Full workspace LOC and test counts, git log statistics, report sampling

## Not done (and why)

- No benchmark re-execution: model runs are slow on this laptop and would consume hours;
  artifacts were checked against documented numbers instead.
- No MiniGrid multi-room sweeps: the project's runs are recorded; one map round trip was
  enough to verify the mechanism.
- No full read of `apps/` code, `experiments/kvprobe`, or every Python script.
- No live re-run of the external-LLM feeding path (needs the user's API key and egress).
- No modification of any project file. The only writes were to `research-dossier/` and
  `/tmp/opencode/`.
