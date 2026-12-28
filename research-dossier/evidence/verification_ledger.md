# Verification ledger

Every check performed in this audit, with its result. Commands were run from the repository
root on 2026-12-20 unless noted. Nothing in the project was modified.

| # | Claim checked | Method | Result |
|---|---|---|---|
| V1 | Core library tests pass | `cargo test -p mosaic-core` | PASS: 126 passed, 0 failed |
| V2 | Env tests pass | `cargo test -p mosaic-env` | PASS: 91 passed |
| V3 | CLI tests pass | `cargo test -p mosaic-cli` | PASS: 7 passed |
| V4 | KV adapter is bit-exact with the real model | `cargo test --workspace` (loads `models/granite-4.0-h-1b-Q4_K_M.gguf`) | PASS: `restored_state_reproduces_logits_exactly`, `two_forks_diverge_independently` |
| V5 | No external Rust dependencies | Read all four `Cargo.toml` | CONFIRMED: only path dependencies |
| V6 | Mind Image reload identity and routing | `mosaic-cli image verify mind.mosaic` | PASS, fingerprint printed |
| V7 | Ledger integrity of a shipped image | `mosaic-cli image show mind.mosaic` | `ledger OK`, 87 records, 2 verified facets |
| V8 | Nemotron image | `mosaic-cli image show mind-nemotron.mosaic` | identity v218, 68 arity-2 facets, ledger OK |
| V9 | Assimilation from data | `mosaic-cli assimilate --dataset arith.csv` | COMMIT `(add v0 v1)`, fit 1.0, held-out 1.0 |
| V10 | Answer after source removal (numeric) | `ask --inputs 3,9`, CSV renamed away | 12 before and after |
| V11 | Text assimilation | `assimilate-text` on `item-N -> N!` | COMMIT `strip_prefix[item-] | add_suffix[!]`, held-out 1.00 |
| V12 | Answer after source removal (text) | `apply-text item-42`, TSV renamed away | `42!` before and after |
| V13 | Image reload after the demos | `image verify mind.mosaic` (in /tmp) | PASS |
| V14 | Spatial map persists and reloads | `map-image save` then `load` on Empty-5x5 | Identical signature: 84 known cells, views 6, dropped 42, same pose, descriptor, goal path |
| V15 | Arity-index baseline | `ablate --methods 800 --queries 300`; raw report | flat 15180, hier 6000, index 6000, ratio 2.530 in 3 runs |
| V16 | Real-image ablation on the shipped image | `ablate-image --image mind.mosaic --queries 300` | ratio 1.000: only one arity present (the documented 2.00x run used a different image) |
| V17 | Clippy cleanliness | `cargo clippy --workspace --all-targets -D warnings` | FAIL: 3 warnings (`question_mark` in `journal.rs`, `type_complexity` in `spatial.rs`, `is_multiple_of` in the CLI) |
| V18 | Benchmark artifacts match documents | Opened `summary.json` for HellaSwag, MMLU, GSM8K, HumanEval, LoCoMo, ARC-AGI, PPL | MATCH (0.50, 0.40, 0.65, 0.60, F1 0.0, 0.0, PPL 13.23) |
| V19 | Eight-organ pool | Opened `reports/vram-pooled-20261218-115843/protocol.txt` | `peak_vram_mib=1967`, 9 processes exit 0, RAM peak an upper bound |
| V20 | Multi-room Monte Carlo numbers | Averaged per-seed rows in `reports/spatial-mcts-20261219-112444/runs.txt` | 0.422 / 0.422 / 0.722, matches docs |
| V21 | Progress server binds loopback | Code read `feed_cmd.rs` | `TcpListener::bind(("127.0.0.1", port))` + Host allow-list |
| V22 | API key not on argv or disk | Code read `feed_cmd.rs` | Key from env, passed through curl stdin config |
| V23 | No secrets in the repository | Regex scan of source/docs | No project secret; only vendored llama.cpp test strings |
| V24 | Working tree is not the tagged history | `git status`, `git diff --stat` | 19 modified files, 938 insertions, uncommitted |

## Not verified in this audit

- Benchmark numbers were not re-executed (cost); only artifacts sampled.
- Multi-room MiniGrid sweeps were not re-run; one map save/load was.
- The external-LLM feed path was not executed (needs the user's key and network).
- The 2.00x real-image hierarchy run could not be reproduced on the shipped image (V16);
  its artifact is not in `reports/`.
- The experience-learning before/after number exists only as a unit test.
- Claims in `docs/STATUS.md` that cite report directories were checked only where the
  directory was sampled (see `evidence/experiment_inventory.md`).
